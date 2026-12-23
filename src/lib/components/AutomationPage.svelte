<script>
  import { onMount, tick } from "svelte";
  import {
    Check,
    CheckCircle2,
    ChevronDown,
    ChevronUp,
    Copy,
    Database,
    Download,
    ExternalLink,
    Globe,
    Layers,
    LoaderCircle,
    Pencil,
    Play,
    Plus,
    Repeat,
    RotateCcw,
    SlidersHorizontal,
    Sparkles,
    Square,
    Trash2,
    Workflow,
  } from "lucide-svelte";
  import { command, errorMessage, streamAiChat } from "../api.js";
  import { getActiveAiConfig, getActiveProvider, loadAiStore } from "../ai-config.js";

  let {
    desktop = false,
    active = false,
    aiStore = $bindable(loadAiStore()),
    onopenconfig,
    onnotify,
    onopenurl,
  } = $props();

  let currentProvider = $derived(getActiveProvider(aiStore));
  let activeAiConfig = $derived(getActiveAiConfig(aiStore));
  let modelMenuOpen = $state(false);
  let activeModelDisplay = $derived(
    currentProvider?.activeModel
      ? (currentProvider.name ? `${currentProvider.name} / ${currentProvider.activeModel}` : currentProvider.activeModel)
      : "选择模型",
  );

  function selectAiModel(pid, mid) {
    aiStore.activeProviderId = pid;
    const target = aiStore.providers.find((p) => p.id === pid);
    if (target) target.activeModel = mid;
    modelMenuOpen = false;
  }

  const SPLIT_KEY = "mudu-automation-split-top";
  function loadSplitRatio() {
    try {
      const n = Number(localStorage.getItem(SPLIT_KEY));
      if (Number.isFinite(n) && n >= 0.35 && n <= 0.82) return n;
    } catch {}
    return 0.62;
  }
  let topRatio = $state(loadSplitRatio());
  let draggingSplit = $state(false);
  let workspaceEl = $state(/** @type {HTMLElement | null} */ (null));
  let browserHostEl = $state(/** @type {HTMLElement | null} */ (null));
  let browserPreviewOn = $state(true);
  let lastPreviewUrl = $state("");

  async function syncBrowserPreviewRect(forceUrl = null) {
    if (!desktop) return;
    if (!active || !browserPreviewOn || !browserHostEl || modelMenuOpen) {
      if (!active || !browserPreviewOn || !browserHostEl) {
        await command("set_ai_dom_worker_preview", {
          visible: false,
          x: 0,
          y: 0,
          width: 120,
          height: 120,
          url: null,
        }).catch(() => {});
      }
      return;
    }
    const rect = browserHostEl.getBoundingClientRect();
    if (rect.width < 120 || rect.height < 120) return;
    await command("set_ai_dom_worker_preview", {
      visible: true,
      x: Math.round(rect.left),
      y: Math.round(rect.top),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
      url: forceUrl || null,
    }).catch(() => {});
  }

  function refreshBrowserPreview() {
    const url = activeTask?.url?.trim() || "";
    if (!url || !/^https?:\/\//i.test(url)) return;
    lastPreviewUrl = url;
    syncBrowserPreviewRect(url);
  }

  function startVerticalResize(event) {
    if (!workspaceEl) return;
    event.preventDefault();
    draggingSplit = true;
    const target = event.currentTarget;
    target?.setPointerCapture?.(event.pointerId);
    const onMove = (e) => {
      if (!workspaceEl) return;
      const box = workspaceEl.getBoundingClientRect();
      const usable = Math.max(240, box.height - 48);
      const next = Math.max(0.35, Math.min(0.82, (e.clientY - (box.top + 48)) / usable));
      topRatio = next;
      requestAnimationFrame(() => syncBrowserPreviewRect(null));
    };
    const onUp = () => {
      draggingSplit = false;
      try { localStorage.setItem(SPLIT_KEY, String(topRatio)); } catch {}
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      requestAnimationFrame(() => syncBrowserPreviewRect(null));
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  $effect(() => {
    const _a = active;
    const _p = browserPreviewOn;
    const _o = aiPaneOpen;
    const _t = topRatio;
    const _id = activeTaskId;
    const _url = activeTask?.url?.trim() || "";
    if (!desktop) return;
    if (!_a || !_p) {
      command("set_ai_dom_worker_preview", {
        visible: false,
        x: 0,
        y: 0,
        width: 120,
        height: 120,
        url: null,
      }).catch(() => {});
      return;
    }
    const targetUrl = _url && /^https?:\/\//i.test(_url) && lastPreviewUrl !== _url
      ? _url
      : null;
    if (targetUrl) lastPreviewUrl = targetUrl;
    const raf = requestAnimationFrame(() => syncBrowserPreviewRect(targetUrl));
    return () => cancelAnimationFrame(raf);
  });

  const STORAGE_KEY = "mudu-automation-tasks-v1";

  const TEMPLATES = [
    {
      id: "tpl-linuxdo-welfare",
      name: "LINUX DO · 福利羊毛",
      badge: "社区",
      url: "https://linux.do/c/welfare/36",
      maxScrolls: 5,
      scrollStepPx: 950,
      waitMs: 1800,
      stopNoNew: 2,
      selector: ".topic-list-item",
      includeKeyword: "",
      excludeKeyword: "",
    },
    {
      id: "tpl-hf-papers",
      name: "HF Papers · 每日论文",
      badge: "学术",
      url: "https://huggingface.co/papers",
      maxScrolls: 4,
      scrollStepPx: 1100,
      waitMs: 1500,
      stopNoNew: 2,
      selector: "main",
      includeKeyword: "",
      excludeKeyword: "",
    },
    {
      id: "tpl-hn-top",
      name: "Hacker News · 热榜",
      badge: "开发",
      url: "https://news.ycombinator.com/",
      maxScrolls: 2,
      scrollStepPx: 900,
      waitMs: 1200,
      stopNoNew: 1,
      selector: ".titleline",
      includeKeyword: "",
      excludeKeyword: "",
    },
  ];

  /** @type {Array<{ id: "scroll" | "paginate" | "api" | "detail" | "direct", label: string, short: string }>} */
  const MODE_OPTIONS = [
    { id: "scroll", label: "滚动加载", short: "滚动" },
    { id: "paginate", label: "分页点击", short: "分页" },
    { id: "api", label: "接口直采", short: "API" },
    { id: "detail", label: "列表→详情", short: "下钻" },
    { id: "direct", label: "零浏览器解析", short: "直连" },
  ];

  function modeLabel(mode) {
    return MODE_OPTIONS.find((m) => m.id === mode)?.label || "滚动加载";
  }

  function createTask(tpl) {
    return {
      id: `auto-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      name: tpl?.name || "新建采集流程",
      url: tpl?.url || "https://linux.do/c/welfare/36",
      mode: /** @type {"scroll" | "paginate" | "api" | "detail" | "direct"} */ (tpl?.mode || "scroll"),
      apiUrl: tpl?.apiUrl ?? "",
      nextSelector: tpl?.nextSelector ?? "",
      detailLimit: tpl?.detailLimit ?? 5,
      maxScrolls: tpl?.maxScrolls ?? 4,
      scrollStepPx: tpl?.scrollStepPx ?? 900,
      waitMs: tpl?.waitMs ?? 1800,
      stopNoNew: tpl?.stopNoNew ?? 2,
      selector: tpl?.selector ?? "",
      includeKeyword: tpl?.includeKeyword ?? "",
      excludeKeyword: tpl?.excludeKeyword ?? "",
      seenUrls: /** @type {string[]} */ ([]),
      lastRunAt: 0,
      lastItems: /** @type {Array<{ title: string, url: string, meta?: string, stats?: string, summary?: string, isNew: boolean, foundAt: number }>} */ ([]),
    };
  }

  function loadTasks() {
    try {
      if (typeof localStorage !== "undefined") {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (raw) {
          const parsed = JSON.parse(raw);
          if (Array.isArray(parsed) && parsed.length > 0) {
            return parsed.map((t) => ({
              ...createTask(t),
              ...t,
              seenUrls: Array.isArray(t.seenUrls) ? t.seenUrls : [],
              lastItems: Array.isArray(t.lastItems) ? t.lastItems : [],
            }));
          }
        }
      }
    } catch {}
    return TEMPLATES.map((t) => ({ ...createTask(t), id: `init-${t.id}` }));
  }

  const initialTasks = loadTasks();
  let tasks = $state(initialTasks);
  let activeTaskId = $state(initialTasks[0]?.id || "");
  let editingTaskId = $state("");
  let editingTaskName = $state("");
  let hydrated = $state(false);
  let dbWritable = $state(false);
  let saveTimer = null;

  /** @type {"trace" | "apis" | "params"} */
  let debugTab = $state("trace");
  /** @type {"entry" | "navigate" | "loop" | "extract" | "output"} */
  let selectedNode = $state("navigate");
  let onlyNew = $state(false);
  let copied = $state("");
  let nlPrompt = $state("");
  let aiGenerating = $state(false);
  let aiPaneOpen = $state(true);
  /** @type {Array<{ id: string, role: "user" | "assistant", text: string, taskId?: string, taskName?: string, mode?: string, url?: string, source?: string }>} */
  let aiMessages = $state([]);
  let runningTaskId = $state("");
  let running = $derived(Boolean(runningTaskId));
  let stopRequested = $state(false);

  /** @type {Record<string, { status: "idle" | "running" | "done" | "error", activeNode: string, nodeMs: Record<string, number>, logs: Array<{ at: string, node: string, level: "info" | "ok" | "warn" | "err", text: string }>, progressText: string, apiTaps: Array<{ url: string, method: string, status: number, keys: string[], sample: string }>, listCandidates: Array<{ selector: string, count: number, sampleTitle: string }>, pagination: { text: string, selector: string, href: string } | null }>} */
  let runStates = $state({});

  function getRunState(id) {
    return (
      runStates[id] || {
        status: "idle",
        activeNode: "",
        nodeMs: {},
        logs: [],
        progressText: "",
        apiTaps: [],
        listCandidates: [],
        pagination: null,
      }
    );
  }

  function patchRunState(id, patch) {
    const prev = getRunState(id);
    runStates = { ...runStates, [id]: { ...prev, ...patch } };
  }

  let activeTask = $derived(tasks.find((t) => t.id === activeTaskId) ?? tasks[0]);
  let activeRun = $derived(activeTask ? getRunState(activeTask.id) : getRunState(""));
  let activeIsRunning = $derived(Boolean(activeTask && runningTaskId === activeTask.id));
  let filteredItems = $derived.by(() => {
    const list = activeTask?.lastItems || [];
    return onlyNew ? list.filter((it) => it.isNew) : list;
  });
  let newCount = $derived((activeTask?.lastItems || []).filter((it) => it.isNew).length);

  $effect(() => {
    if (!hydrated) return;
    const snapshot = JSON.stringify(
      tasks.map((t) => ({
        ...t,
        seenUrls: (t.seenUrls || []).slice(-800),
        lastItems: (t.lastItems || []).slice(0, 300),
      })),
    );
    try {
      if (typeof localStorage !== "undefined") {
        localStorage.setItem(STORAGE_KEY, snapshot);
      }
    } catch {}
    if (desktop && dbWritable) {
      if (saveTimer) clearTimeout(saveTimer);
      saveTimer = setTimeout(() => {
        command("set_app_setting", { key: STORAGE_KEY, value: snapshot }).catch(() => {});
      }, 450);
    }
  });

  onMount(() => {
    const onResize = () => requestAnimationFrame(() => syncBrowserPreviewRect(null));
    window.addEventListener("resize", onResize);
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(onResize) : null;
    if (ro && browserHostEl) ro.observe(browserHostEl);
    if (desktop) {
      command("get_app_settings")
        .then((kv) => {
          const raw = kv?.[STORAGE_KEY];
          let localTasks = null;
          try { localTasks = JSON.parse(localStorage.getItem(STORAGE_KEY) || "null"); } catch {}
          if (!raw || (Array.isArray(localTasks) && localTasks.length > 0)) {
            dbWritable = true;
            return;
          }
          const parsed = JSON.parse(raw);
          if (Array.isArray(parsed) && parsed.length > 0) {
            tasks = parsed.map((t) => ({
              ...createTask(t),
              ...t,
              seenUrls: Array.isArray(t.seenUrls) ? t.seenUrls : [],
              lastItems: Array.isArray(t.lastItems) ? t.lastItems : [],
            }));
            activeTaskId = tasks[0]?.id || "";
            dbWritable = true;
          }
        })
        .catch(() => {})
        .finally(() => (hydrated = true));
    } else {
      hydrated = true;
    }
    return () => {
      window.removeEventListener("resize", onResize);
      ro?.disconnect();
    };
  });

  function domainOf(raw) {
    try {
      return new URL(raw).host;
    } catch {
      return raw || "";
    }
  }

  function fmtMs(ms) {
    if (!ms && ms !== 0) return "";
    return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${Math.round(ms)}ms`;
  }

  function selectNode(nodeId) {
    selectedNode = nodeId;
    debugTab = "params";
  }

  function openWorkflow(id) {
    activeTaskId = id;
    const targetTask = tasks.find((t) => t.id === id);
    const nextUrl = targetTask?.url?.trim() || "";
    if (desktop && browserPreviewOn && nextUrl && /^https?:\/\//i.test(nextUrl)) {
      lastPreviewUrl = nextUrl;
      requestAnimationFrame(() => syncBrowserPreviewRect(nextUrl));
    }
  }

  function createWorkflow(tpl = null) {
    const fresh = createTask(tpl || { name: `采集流程 ${tasks.length + 1}`, url: "https://linux.do/c/welfare/36" });
    tasks = [fresh, ...tasks];
    activeTaskId = fresh.id;
    selectedNode = "navigate";
    debugTab = "params";
  }

  async function startRenameWorkflow(task) {
    editingTaskId = task.id;
    editingTaskName = task.name || "未命名流程";
    await tick();
    const el = document.getElementById(`flow-rename-${task.id}`);
    if (el instanceof HTMLInputElement) {
      el.focus();
      el.select();
    }
  }

  function commitRenameWorkflow() {
    if (!editingTaskId) return;
    const clean = editingTaskName.trim();
    if (clean) {
      tasks = tasks.map((t) => (t.id === editingTaskId ? { ...t, name: clean } : t));
    }
    editingTaskId = "";
    editingTaskName = "";
  }

  function cancelRenameWorkflow() {
    editingTaskId = "";
    editingTaskName = "";
  }

  function deleteWorkflow(id) {
    if (editingTaskId === id) cancelRenameWorkflow();
    if (tasks.length <= 1) {
      onnotify?.("至少保留一个流程");
      return;
    }
    const next = tasks.filter((t) => t.id !== id);
    tasks = next;
    if (activeTaskId === id) activeTaskId = next[0].id;
  }

  /** @param {string} id @param {string} node @param {string} text @param {"info" | "ok" | "warn" | "err"} [level] */
  function pushLog(id, node, text, level = "info") {
    const now = new Date();
    const at = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}:${String(now.getSeconds()).padStart(2, "0")}`;
    const prev = getRunState(id).logs;
    patchRunState(id, { logs: [{ at, node, level, text }, ...prev].slice(0, 80) });
  }

  function canonicalUrl(raw) {
    try {
      const u = new URL(String(raw || "").trim());
      u.hash = "";
      return u.href.replace(/\/$/, "");
    } catch {
      return String(raw || "").trim();
    }
  }

  function matchesFilter(title, url, incRaw, excRaw) {
    const hay = `${title} ${url}`.toLowerCase();
    const inc = String(incRaw || "").split(/[,，\s]+/).map((s) => s.trim().toLowerCase()).filter(Boolean);
    const exc = String(excRaw || "").split(/[,，\s]+/).map((s) => s.trim().toLowerCase()).filter(Boolean);
    if (inc.length > 0 && !inc.some((k) => hay.includes(k))) return false;
    if (exc.length > 0 && exc.some((k) => hay.includes(k))) return false;
    return true;
  }

  function ingestResult(res, seenPrev, seenRun, out, task) {
    let added = 0;
    const now = Date.now();
    const cards = Array.isArray(res?.cards) ? res.cards : [];
    const source = cards.length > 0 ? cards : (Array.isArray(res?.links) ? res.links : []);
    for (const l of source) {
      const href = canonicalUrl(l?.url || l?.href);
      const title = String(l?.title || l?.text || "").replace(/\s+/g, " ").trim();
      if (!href || !/^https?:\/\//i.test(href) || title.length < 3) continue;
      if (seenRun.has(href)) continue;
      if (!matchesFilter(title, href, task.includeKeyword, task.excludeKeyword)) continue;
      seenRun.add(href);
      out.push({
        title,
        url: href,
        meta: String(l?.meta || "").trim(),
        stats: String(l?.stats || "").trim(),
        summary: String(l?.summary || "").trim(),
        isNew: !seenPrev.has(href),
        foundAt: now,
      });
      added++;
    }
    return added;
  }

  function mergeRunMeta(taskId, res) {
    const prev = getRunState(taskId);
    const nextApis = [...(prev.apiTaps || [])];
    for (const a of Array.isArray(res?.apiTaps) ? res.apiTaps : []) {
      if (!a?.url || nextApis.some((x) => x.url === a.url && x.method === a.method)) continue;
      nextApis.unshift(a);
    }
    const nextCands = Array.isArray(res?.listCandidates) && res.listCandidates.length > 0
      ? res.listCandidates
      : prev.listCandidates || [];
    patchRunState(taskId, {
      apiTaps: nextApis.slice(0, 24),
      listCandidates: nextCands.slice(0, 6),
      pagination: res?.pagination || prev.pagination || null,
    });
  }

  function sleepWithJitter(baseMs) {
    const ms = Math.max(400, Math.round(baseMs * (0.75 + Math.random() * 0.5)));
    return new Promise((r) => setTimeout(r, ms));
  }

  function heuristicDraftFromPrompt(text) {
    /** @type {"scroll" | "paginate" | "api" | "detail" | "direct"} */
    let mode = "scroll";
    if (/rss|atom|xml|feed|零浏览器|直连/i.test(text)) mode = "direct";
    else if (/api|json|接口/i.test(text)) mode = "api";
    else if (/详情|下钻|摘要|全文/i.test(text)) mode = "detail";
    else if (/翻页|分页|下一页|第\s*\d+\s*页/i.test(text)) mode = "paginate";

    const urlMatch = text.match(/https?:\/\/[^\s，。；]+/i);
    let url = urlMatch ? urlMatch[0] : "";
    let selector = "";
    let name = text.replace(/https?:\/\/[^\s，。；]+/i, "").trim().slice(0, 18) || "AI 采集流程";
    if (!urlMatch) {
      if (/福利|welfare/i.test(text)) {
        url = "https://linux.do/c/welfare/36";
        selector = ".topic-list-item";
        name = "LINUX DO · 福利羊毛";
      } else if (/hf|hugging|论文/i.test(text)) {
        url = "https://huggingface.co/papers";
        selector = "main";
        name = "HF Papers · 每日论文";
      } else if (/hn|hacker/i.test(text)) {
        url = "https://news.ycombinator.com/";
        selector = ".athing";
        name = "Hacker News · 热榜";
      }
    }
    const sm = text.match(/(?:滚|滚动|翻|前)\s*(\d{1,2})\s*(?:次|下|屏|页)/);
    const maxScrolls = sm ? Math.max(1, Math.min(30, Number(sm[1]))) : 4;
    const dm = text.match(/(?:前|抓|看)\s*(\d{1,2})\s*(?:篇|条)/);
    const detailLimit = dm ? Math.max(1, Math.min(20, Number(dm[1]))) : 5;
    const km = text.match(/(?:筛选|过滤|包含|只要)[:：\s]*([^\s，。；]+)/);
    const includeKeyword = km ? km[1] : "";
    const em = text.match(/(?:排除|不要|跳过)[:：\s]*([^\s，。；]+)/);
    const excludeKeyword = em ? em[1] : "";
    return {
      name,
      url,
      mode,
      apiUrl: mode === "api" && /\.json(\?|$)/i.test(url) ? url : "",
      nextSelector: "",
      selector,
      maxScrolls,
      scrollStepPx: 950,
      waitMs: 1800,
      stopNoNew: 2,
      detailLimit,
      includeKeyword,
      excludeKeyword,
      reason: "本地规则解析生成（未配置或跳过 LLM 调用）",
    };
  }

  function extractJsonObject(raw) {
    const fenced = String(raw || "").match(/```(?:json)?\s*([\s\S]*?)```/i);
    const text = fenced ? fenced[1].trim() : String(raw || "").trim();
    const start = text.indexOf("{");
    const end = text.lastIndexOf("}");
    if (start >= 0 && end > start) {
      return JSON.parse(text.slice(start, end + 1));
    }
    return JSON.parse(text);
  }

  async function generateWorkflowWithAi(promptOverride = "") {
    const text = (promptOverride || nlPrompt).trim();
    if (!text || aiGenerating) return;
    aiPaneOpen = true;
    aiMessages = [
      ...aiMessages,
      { id: `u-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`, role: "user", text },
    ];
    nlPrompt = "";
    aiGenerating = true;
    let draft = null;
    let usedLlm = false;

    try {
      const cfg = activeAiConfig;
      const canCallLlm = Boolean(
        cfg?.baseUrl?.trim() &&
          cfg?.model?.trim() &&
          (cfg?.apiKey?.trim() || /127\.0\.0\.1|localhost/i.test(cfg.baseUrl)),
      );

      if (canCallLlm) {
        const sysPrompt = `你是暮读自动化采集架构师。请根据用户一句话需求，自动设计一条最合理的网页采集流水线，并只返回合法 JSON 对象（不要额外解释）：
{
  "name": "简短中文流程名（<=18字）",
  "url": "完整目标网址",
  "mode": "scroll|paginate|api|detail|direct 五选一",
  "apiUrl": "仅当 mode=api 且你确切知道 JSON 接口地址时填写，否则为空字符串",
  "nextSelector": "仅当 mode=paginate 时可选填写下一页选择器，否则为空字符串",
  "selector": "列表项 CSS 选择器，不确定则留空",
  "maxScrolls": 1到20的整数,
  "scrollStepPx": 500到1600的整数,
  "waitMs": 800到4000的整数,
  "stopNoNew": 1到4的整数,
  "detailLimit": 1到20的整数,
  "includeKeyword": "包含关键词（空格分隔，无则空）",
  "excludeKeyword": "排除关键词（空格分隔，无则空）",
  "reason": "一句话说明为什么选该模式与参数"
}
策略选择准则：
- RSS/Atom/XML/静态JSON：选 direct
- 明确要 API/接口 或 Discourse/HF 等有 JSON 接口且追求速度：选 api（例如 linux.do/c/welfare/36 可用 https://linux.do/c/welfare/36.json）
- 传统页码/下一页（如 Hacker News）：选 paginate
- 需要点进详情页抓正文摘要：选 detail
- 无限下拉/懒加载列表：选 scroll`;

        let rawContent = "";
        await streamAiChat(
          { ...cfg, systemPrompt: sysPrompt },
          [
            { role: "system", content: sysPrompt },
            { role: "user", content: text },
          ],
          (evt) => {
            if (evt?.type === "delta" && evt.text) rawContent += evt.text;
          },
        );
        const parsed = extractJsonObject(rawContent);
        if (parsed && typeof parsed === "object" && parsed.url) {
          draft = parsed;
          usedLlm = true;
        }
      }
    } catch {
      // Fall back to deterministic parser below
    }

    if (!draft) {
      draft = heuristicDraftFromPrompt(text);
    }

    const validModes = new Set(["scroll", "paginate", "api", "detail", "direct"]);
    const mode = /** @type {"scroll" | "paginate" | "api" | "detail" | "direct"} */ (
      validModes.has(draft.mode) ? draft.mode : "scroll"
    );
    const requestedUrl = String(draft.url || "").trim();
    let validUrl = false;
    try { validUrl = ["https:", "http:"].includes(new URL(requestedUrl).protocol); } catch {}
    if (!validUrl) {
      aiMessages = [...aiMessages, {
        id: `a-${Date.now()}`, role: "assistant",
        text: "请提供要采集的网站名称或网址。",
      }];
      aiGenerating = false;
      return;
    }
    const fresh = createTask({
      name: String(draft.name || "AI 采集流程").trim().slice(0, 36),
      url: requestedUrl,
      mode,
      apiUrl: String(draft.apiUrl || "").trim(),
      nextSelector: String(draft.nextSelector || "").trim(),
      selector: String(draft.selector || "").trim(),
      maxScrolls: Math.max(1, Math.min(30, Number(draft.maxScrolls) || 4)),
      scrollStepPx: Math.max(300, Math.min(4000, Number(draft.scrollStepPx) || 950)),
      waitMs: Math.max(600, Math.min(8000, Number(draft.waitMs) || 1800)),
      stopNoNew: Math.max(1, Math.min(6, Number(draft.stopNoNew) || 2)),
      detailLimit: Math.max(1, Math.min(20, Number(draft.detailLimit) || 5)),
      includeKeyword: String(draft.includeKeyword || "").trim(),
      excludeKeyword: String(draft.excludeKeyword || "").trim(),
    });

    tasks = [fresh, ...tasks];
    activeTaskId = fresh.id;
    selectedNode = "entry";
    debugTab = "trace";
    const reasonText = String(draft.reason || `已自动选择「${modeLabel(mode)}」策略`).trim();
    patchRunState(fresh.id, {
      status: "idle",
      activeNode: "",
      nodeMs: {},
      logs: [],
      progressText: `AI 已创建流水线 · 策略：${modeLabel(mode)}`,
    });
    pushLog(fresh.id, "entry", `${usedLlm ? "LLM" : "规则"} 生成流程「${fresh.name}」：${reasonText}`, "ok");
    aiMessages = [
      ...aiMessages,
      {
        id: `a-${Date.now()}-${Math.random().toString(36).slice(2, 5)}`,
        role: "assistant",
        text: reasonText,
        taskId: fresh.id,
        taskName: fresh.name,
        mode: modeLabel(mode),
        url: fresh.url,
        source: usedLlm ? "LLM" : "规则",
      },
    ];
    aiGenerating = false;
    onnotify?.(`AI 已创建「${fresh.name}」（${modeLabel(mode)}）`);
  }

  function findJsonListArray(obj, depth = 0) {
    if (depth > 4 || !obj) return [];
    if (Array.isArray(obj)) {
      if (obj.length > 0 && obj[0] && typeof obj[0] === "object") return obj;
      return [];
    }
    if (typeof obj !== "object") return [];
    const prefer = ["topics", "topic_list", "items", "list", "results", "hits", "data", "entries", "records", "articles", "papers"];
    for (const k of prefer) {
      if (k in obj) {
        const found = findJsonListArray(obj[k], depth + 1);
        if (found.length > 0) return found;
      }
    }
    for (const v of Object.values(obj)) {
      const found = findJsonListArray(v, depth + 1);
      if (found.length > 0) return found;
    }
    return [];
  }

  function salvageJsonArrayItems(rawText) {
    const s = String(rawText || "");
    const startIdx = s.indexOf("[");
    if (startIdx < 0) return [];
    const items = [];
    let depth = 0;
    let objStart = -1;
    let inStr = false;
    let esc = false;
    for (let i = startIdx + 1; i < s.length; i++) {
      const ch = s[i];
      if (inStr) {
        if (esc) esc = false;
        else if (ch === "\\") esc = true;
        else if (ch === '"') inStr = false;
        continue;
      }
      if (ch === '"') {
        inStr = true;
        continue;
      }
      if (ch === "{") {
        if (depth === 0) objStart = i;
        depth++;
      } else if (ch === "}") {
        depth--;
        if (depth === 0 && objStart >= 0) {
          try {
            items.push(JSON.parse(s.slice(objStart, i + 1)));
          } catch {}
          objStart = -1;
          if (items.length >= 120) break;
        }
      }
    }
    return items;
  }

  function extractItemsFromJson(rawText, baseUrl) {
    let arr = [];
    const cleaned = String(rawText || "").trim();
    if (!cleaned) return [];
    try {
      const parsed = JSON.parse(cleaned);
      arr = findJsonListArray(parsed);
      if (arr.length === 0 && parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        arr = [parsed];
      }
    } catch {
      arr = salvageJsonArrayItems(cleaned);
    }
    const out = [];
    for (const row of arr) {
      if (!row || typeof row !== "object") continue;
      const paper = row.paper && typeof row.paper === "object" ? row.paper : null;
      const title = String(
        paper?.title || row.title || row.name || row.headline || row.subject || "",
      ).replace(/\s+/g, " ").trim();
      let href = String(
        row.url || row.link || row.html_url || row.permalink || paper?.projectPage || paper?.githubRepo || "",
      ).trim();
      if (!href && paper?.id) {
        href = `https://huggingface.co/papers/${paper.id}`;
      } else if (!href && row.slug && row.id && baseUrl.includes("linux.do")) {
        href = `https://linux.do/t/${row.slug}/${row.id}`;
      } else if (!href && row.objectID && baseUrl.includes("algolia.com")) {
        href = `https://news.ycombinator.com/item?id=${row.objectID}`;
      } else if (href && !/^https?:\/\//i.test(href)) {
        try { href = new URL(href, baseUrl).href; } catch {}
      }
      if (!title || !href || !/^https?:\/\//i.test(href)) continue;

      const authorNames = Array.isArray(paper?.authors)
        ? paper.authors.slice(0, 3).map((a) => (typeof a === "string" ? a : a?.name)).filter(Boolean).join(", ")
        : "";
      const orgName = row.organization?.fullname || paper?.organization?.fullname || row.organization?.name || "";
      const rawDate = String(row.publishedAt || paper?.publishedAt || row.created_at || row.date || "").slice(0, 10);
      const authorSingle = typeof row.author === "string" ? row.author : row.author?.name || "";
      const who = orgName || authorNames || row.submittedBy?.fullname || row.username || row.last_poster_username || authorSingle || row.created_by || "";
      const meta = [who, rawDate].filter(Boolean).join(" · ");

      const statsParts = [];
      const upvotes = paper?.upvotes ?? row.upvotes ?? row.like_count ?? row.points ?? row.score;
      const comments = row.numComments ?? row.posts_count ?? row.comments_count ?? row.num_comments;
      if (Number(upvotes) > 0) statsParts.push(`${upvotes} 赞`);
      if (Number(comments) > 0) statsParts.push(`${comments} 评`);
      if (Number(row.views) > 0) statsParts.push(`${row.views} 浏览`);
      if (Number(paper?.githubStars) > 0) statsParts.push(`★ ${paper.githubStars}`);

      const summary = String(
        paper?.ai_summary || row.excerpt || row.summary || paper?.summary || row.description || "",
      ).replace(/\s+/g, " ").trim().slice(0, 180);

      out.push({
        title: title.slice(0, 180),
        url: href,
        meta: String(meta).slice(0, 80),
        stats: statsParts.join(" · "),
        summary,
      });
      if (out.length >= 120) break;
    }
    return out;
  }

  function extractItemsFromRss(xmlText, baseUrl) {
    try {
      const doc = new DOMParser().parseFromString(xmlText, "text/xml");
      const nodes = [...doc.querySelectorAll("item"), ...doc.querySelectorAll("entry")];
      const out = [];
      for (const n of nodes) {
        const title = (n.querySelector("title")?.textContent || "").replace(/\s+/g, " ").trim();
        let href = (n.querySelector("link")?.getAttribute("href") || n.querySelector("link")?.textContent || "").trim();
        if (href && !/^https?:\/\//i.test(href)) {
          try { href = new URL(href, baseUrl).href; } catch {}
        }
        if (!title || !href) continue;
        const meta = (n.querySelector("pubDate, updated, published")?.textContent || "").trim().slice(0, 32);
        const summary = (n.querySelector("description, summary, content")?.textContent || "").replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim().slice(0, 140);
        out.push({ title: title.slice(0, 160), url: href, meta, stats: "", summary });
        if (out.length >= 120) break;
      }
      return out;
    } catch {
      return [];
    }
  }

  async function runActiveTask() {
    const task = activeTask;
    if (!task || running) return;
    const mode = task.mode || "scroll";
    if (!desktop && mode !== "direct") {
      onnotify?.("浏览器抓取模式仅在桌面端可用（可切换「零浏览器解析」）");
      return;
    }
    const targetUrl = String(task.url || "").trim();
    if (!/^https?:\/\//i.test(targetUrl)) {
      onnotify?.("请先在「打开目标网页」节点填写有效网址");
      selectedNode = "navigate";
      debugTab = "params";
      return;
    }

    const taskId = task.id;
    runningTaskId = taskId;
    stopRequested = false;
    debugTab = "trace";
    const nodeMs = {};
    patchRunState(taskId, {
      status: "running",
      activeNode: "entry",
      nodeMs: {},
      logs: [],
      progressText: `初始化「${modeLabel(mode)}」模式…`,
    });

    const maxScrolls = Math.max(1, Math.min(30, Number(task.maxScrolls) || 4));
    const scrollStepPx = Math.max(300, Math.min(4000, Number(task.scrollStepPx) || 900));
    const waitMs = Math.max(600, Math.min(8000, Number(task.waitMs) || 1800));
    const stopNoNew = Math.max(1, Math.min(6, Number(task.stopNoNew) || 2));
    const detailLimit = Math.max(1, Math.min(20, Number(task.detailLimit) || 5));
    const selector = String(task.selector || "").trim() || null;

    const seenPrev = new Set(task.seenUrls || []);
    const seenRun = new Set();
    const collected = [];
    let consecutiveNoNew = 0;

    try {
      nodeMs.entry = 80;
      pushLog(taskId, "entry", `启动流程「${task.name}」 · 策略：${modeLabel(mode)}`, "ok");

      if (mode === "direct") {
        // 5. Zero-browser direct RSS / Atom / JSON / HTML preview fetch
        patchRunState(taskId, { activeNode: "navigate", nodeMs: { ...nodeMs }, progressText: "零浏览器直连解析中…" });
        const tNav = performance.now();
        let added = 0;
        try {
          const resp = await fetch(targetUrl);
          if (!resp.ok) throw new Error(`目标返回 HTTP ${resp.status}`);
          const body = await resp.text();
          const trimmed = body.trim();
          const parsedCards = trimmed.startsWith("{") || trimmed.startsWith("[")
            ? extractItemsFromJson(body, targetUrl)
            : extractItemsFromRss(body, targetUrl);
          added = ingestResult({ cards: parsedCards }, seenPrev, seenRun, collected, task);
          nodeMs.navigate = Math.round(performance.now() - tNav);
          pushLog(taskId, "navigate", `直连 HTTP ${resp.status}，解析到 ${added} 条记录`, added > 0 ? "ok" : "warn");
        } catch (fetchErr) {
          if (!desktop || !(fetchErr instanceof TypeError)) throw fetchErr;
          pushLog(taskId, "navigate", `直连受限（可能 CORS）：${errorMessage(fetchErr)}，尝试预览接口…`, "warn");
          if (desktop) {
            const meta = await command("fetch_url_preview", { url: targetUrl });
            if (meta?.title) {
              added = ingestResult({ cards: [{ title: meta.title, url: targetUrl, summary: meta.description || "" }] }, seenPrev, seenRun, collected, task);
              pushLog(taskId, "extract", `预览接口提取到标题：${meta.title}`, "ok");
            }
          }
          nodeMs.navigate = Math.round(performance.now() - tNav);
        }
        nodeMs.loop = 0;
        nodeMs.extract = nodeMs.navigate;
      } else if (mode === "api") {
        // 1. NetworkTap JSON API direct capture
        patchRunState(taskId, { activeNode: "navigate", nodeMs: { ...nodeMs }, progressText: "准备接口直采…" });
        let apiUrl = String(task.apiUrl || "").trim();
        const tNav = performance.now();
        if (!apiUrl) {
          pushLog(taskId, "navigate", "未指定 API URL，先打开页面用 NetworkTap 自动嗅探…", "info");
          const probe = await command("ai_dom_fetch", { url: targetUrl, selector, waitMs, extractMode: "readable" });
          mergeRunMeta(taskId, probe);
          const taps = Array.isArray(probe?.apiTaps) ? probe.apiTaps : [];
          const best = taps.find((a) => (a.keys || []).some((k) => /topic|item|list|data|result|hit|array/i.test(k))) || taps[0];
          if (best?.url) {
            apiUrl = best.url;
            task.apiUrl = apiUrl;
            pushLog(taskId, "extract", `自动命中接口：${apiUrl}`, "ok");
          } else {
            const fallbackAdded = ingestResult(probe, seenPrev, seenRun, collected, task);
            pushLog(taskId, "extract", `未嗅探到 JSON API，已回退页面卡片提取（${fallbackAdded} 条）`, "warn");
          }
        }
        if (apiUrl) {
          patchRunState(taskId, { activeNode: "extract", progressText: `拉取 JSON 接口…` });
          const apiRes = await command("ai_dom_fetch", { url: apiUrl, selector: null, waitMs: 600, extractMode: "raw" });
          const rawJsonText = String(apiRes?.text || "");
          const apiCards = extractItemsFromJson(rawJsonText, apiUrl);
          if (apiCards.length > 0) {
            const added = ingestResult({ cards: apiCards }, seenPrev, seenRun, collected, task);
            pushLog(taskId, "extract", `接口直采完成：共 ${rawJsonText.length} 字符，解析 ${added} 条结构化记录`, "ok");
          } else if (rawJsonText.trim()) {
            const added = ingestResult(
              { cards: [{ title: `接口原始响应（${domainOf(apiUrl)}）`, url: apiUrl, summary: rawJsonText.replace(/\s+/g, " ").slice(0, 260) }] },
              seenPrev,
              seenRun,
              collected,
              task,
            );
            pushLog(taskId, "extract", `未识别出列表结构，已展示原始响应片段（${added} 条）`, "warn");
          } else {
            pushLog(taskId, "extract", "接口返回内容为空", "warn");
          }
        }
        nodeMs.navigate = Math.round(performance.now() - tNav);
        nodeMs.loop = nodeMs.navigate;
        nodeMs.extract = nodeMs.navigate;
      } else {
        // Browser-backed modes: scroll / paginate / detail
        patchRunState(taskId, { activeNode: "navigate", nodeMs: { ...nodeMs }, progressText: "打开目标网页…" });
        const tNav = performance.now();
        const first = await command("ai_dom_fetch", { url: targetUrl, selector, waitMs, extractMode: "readable" });
        nodeMs.navigate = Math.round(performance.now() - tNav);
        mergeRunMeta(taskId, first);
        const firstAdded = ingestResult(first, seenPrev, seenRun, collected, task);
        const modeHint = Array.isArray(first?.cards) && first.cards.length > 0 ? "结构化卡片" : "链接";
        pushLog(taskId, "navigate", `已加载 ${first?.title || targetUrl}（首屏 ${firstAdded} 条${modeHint}）`, "ok");
        if (Array.isArray(first?.listCandidates) && first.listCandidates.length > 0) {
          pushLog(taskId, "extract", `DOM 蒸馏识别到列表选择器：${first.listCandidates[0].selector}（${first.listCandidates[0].count} 项）`, "info");
        }
        if (Array.isArray(first?.apiTaps) && first.apiTaps.length > 0) {
          pushLog(taskId, "extract", `NetworkTap 嗅探到 ${first.apiTaps.length} 个 JSON 接口`, "info");
        }
        if (first?.pagination?.text) {
          pushLog(taskId, "loop", `检测到分页控件：「${first.pagination.text}」`, "info");
        }

        const tLoop = performance.now();
        if (mode === "paginate") {
          // 2. Pagination click / next-page URL loop
          let nextInfo = first?.pagination || null;
          for (let i = 1; i <= maxScrolls; i++) {
            if (stopRequested) {
              pushLog(taskId, "loop", "手动停止，保留已提取结果", "warn");
              break;
            }
            const customSel = String(task.nextSelector || "").trim();
            if (!customSel && !nextInfo?.href && !nextInfo?.selector) {
              pushLog(taskId, "loop", "未检测到下一页控件，分页结束", "warn");
              break;
            }
            patchRunState(taskId, { activeNode: "loop", progressText: `分页采集 ${i}/${maxScrolls}…` });
            await sleepWithJitter(waitMs);
            if (stopRequested) break;

            const tExt = performance.now();
            patchRunState(taskId, { activeNode: "extract" });
            const res = nextInfo?.href && !customSel
              ? await command("ai_dom_fetch", { url: nextInfo.href, selector, waitMs, extractMode: "readable" })
              : await command("ai_dom_interact", {
                  action: "click",
                  selector: customSel || nextInfo.selector,
                  value: null,
                  extractSelector: selector,
                  waitMs: Math.round(waitMs * 0.9),
                });
            nodeMs.extract = Math.round(performance.now() - tExt);
            mergeRunMeta(taskId, res);
            nextInfo = res?.pagination || null;
            const added = ingestResult(res, seenPrev, seenRun, collected, task);
            patchRunState(taskId, { nodeMs: { ...nodeMs } });
            pushLog(taskId, "extract", `第 ${i + 1} 页新增 ${added} 条（累计 ${collected.length}）`, added > 0 ? "ok" : "warn");
            if (added === 0) {
              consecutiveNoNew++;
              if (consecutiveNoNew >= stopNoNew) break;
            } else {
              consecutiveNoNew = 0;
            }
          }
        } else if (mode === "detail") {
          // 4. List -> Detail drill-down loop
          const targets = collected.slice(0, detailLimit);
          pushLog(taskId, "loop", `开始详情页下钻：共 ${targets.length} 条`, "info");
          for (let i = 0; i < targets.length; i++) {
            if (stopRequested) {
              pushLog(taskId, "loop", "手动停止，保留已提取结果", "warn");
              break;
            }
            patchRunState(taskId, { activeNode: "extract", progressText: `下钻详情页 ${i + 1}/${targets.length}…` });
            const tExt = performance.now();
            try {
              const detailRes = await command("ai_dom_fetch", { url: targets[i].url, selector: null, waitMs: Math.min(waitMs, 1600), extractMode: "readable" });
              const snippet = String(detailRes?.text || "").replace(/\s+/g, " ").trim().slice(0, 180);
              if (snippet) targets[i].summary = snippet;
              pushLog(taskId, "extract", `[${i + 1}/${targets.length}] 已提取详情：${targets[i].title.slice(0, 24)}`, "ok");
            } catch (e) {
              pushLog(taskId, "extract", `[${i + 1}/${targets.length}] 详情失败：${errorMessage(e)}`, "warn");
            }
            nodeMs.extract = Math.round(performance.now() - tExt);
            patchRunState(taskId, { nodeMs: { ...nodeMs } });
          }
        } else {
          // 3. Humanized scroll loop
          patchRunState(taskId, { activeNode: "loop", nodeMs: { ...nodeMs }, progressText: `进入滚动循环（0/${maxScrolls}）…` });
          for (let i = 1; i <= maxScrolls; i++) {
            if (stopRequested) {
              pushLog(taskId, "loop", "手动停止，保留已提取结果", "warn");
              break;
            }
            patchRunState(taskId, { activeNode: "loop", progressText: `拟人分段滚动 ${i}/${maxScrolls}（节流抖动等待）…` });
            await sleepWithJitter(waitMs);
            if (stopRequested) break;

            const tExt = performance.now();
            patchRunState(taskId, { activeNode: "extract" });
            const res = await command("ai_dom_interact", {
              action: "scroll",
              selector: null,
              value: String(scrollStepPx),
              extractSelector: selector,
              waitMs: Math.round(waitMs * 0.6),
            });
            nodeMs.extract = Math.round(performance.now() - tExt);
            mergeRunMeta(taskId, res);
            const added = ingestResult(res, seenPrev, seenRun, collected, task);
            patchRunState(taskId, { nodeMs: { ...nodeMs } });

            if (added === 0) {
              consecutiveNoNew++;
              pushLog(taskId, "extract", `滚动 ${i}/${maxScrolls} 无新增（${consecutiveNoNew}/${stopNoNew}）`, "warn");
              if (consecutiveNoNew >= stopNoNew) {
                pushLog(taskId, "loop", "连续无新内容，已触发收敛停机", "ok");
                break;
              }
            } else {
              consecutiveNoNew = 0;
              pushLog(taskId, "extract", `滚动 ${i}/${maxScrolls} 新增 ${added} 条（累计 ${collected.length}）`, "ok");
            }
          }
        }
        nodeMs.loop = Math.round(performance.now() - tLoop);
      }

      const tOut = performance.now();
      patchRunState(taskId, { activeNode: "output", nodeMs: { ...nodeMs }, progressText: "写入增量水位线与数据集…" });
      const nc = collected.filter((it) => it.isNew).length;
      if (collected.length > 0) task.lastItems = collected;
      if (!stopRequested) task.lastRunAt = Date.now();
      task.seenUrls = [...new Set([...(task.seenUrls || []), ...collected.map((it) => it.url)])].slice(-800);
      nodeMs.output = Math.max(40, Math.round(performance.now() - tOut));

      patchRunState(taskId, {
        status: "done",
        activeNode: "",
        nodeMs: { ...nodeMs },
        progressText: `已完成 · 共 ${collected.length} 条（新增 ${nc} 条）`,
      });
      pushLog(taskId, "output", `结果已落地：${collected.length} 条（NEW ${nc}）`, "ok");
      debugTab = "trace";
      requestAnimationFrame(() => syncBrowserPreviewRect(null));
      onnotify?.(`运行完成：共 ${collected.length} 条（新增 ${nc} 条）`);
    } catch (err) {
      const msg = errorMessage(err);
      patchRunState(taskId, { status: "error", activeNode: "", progressText: `失败：${msg}` });
      pushLog(taskId, "output", msg, "err");
      onnotify?.(`流程异常：${msg}`);
    } finally {
      runningTaskId = "";
      stopRequested = false;
    }
  }

  function stopTask() {
    if (!running) return;
    stopRequested = true;
    patchRunState(runningTaskId, { progressText: "正在停止…" });
  }

  function resetWatermark() {
    if (!activeTask) return;
    activeTask.seenUrls = [];
    onnotify?.("已清空水位线");
  }

  async function copyMarkdown() {
    if (filteredItems.length === 0) return;
    const md = filteredItems
      .map((it, i) => {
        const extra = [it.meta, it.stats].filter(Boolean).join(" · ");
        return `${i + 1}. ${it.isNew ? "[NEW] " : ""}[${it.title}](${it.url})${extra ? ` — ${extra}` : ""}`;
      })
      .join("\n");
    await navigator.clipboard.writeText(md).catch(() => {});
    copied = "md";
    setTimeout(() => (copied = ""), 1500);
    onnotify?.("已复制 Markdown");
  }

  function exportJson() {
    if (filteredItems.length === 0) return;
    const blob = new Blob([JSON.stringify({ task: activeTask?.name, items: filteredItems }, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(activeTask?.name || "flow").replace(/[\\/:*?"<>|]/g, "_")}.json`;
    a.click();
    URL.revokeObjectURL(url);
  }

  /** @type {Array<{ id: "entry" | "navigate" | "loop" | "extract" | "output", label: string }>} */
  const NODE_LIST = [
    { id: "entry", label: "流程入口与环境" },
    { id: "navigate", label: "打开目标网页" },
    { id: "loop", label: "滚动采集循环" },
    { id: "extract", label: "提取卡片与链接" },
    { id: "output", label: "结果去重与输出" },
  ];
</script>

<section class="gf-shell" class:ai-closed={!aiPaneOpen} aria-label="GeeFox 风格自动化工作台">
  <aside class="gf-sidebar">
    <button type="button" class="gf-side-add" onclick={() => createWorkflow()}>
      <Plus size={14} /><span>新建流程</span>
    </button>
    <div class="gf-side-label">流程列表（{tasks.length}）</div>
    <div class="gf-side-list">
      {#each tasks as task (task.id)}
        {@const taskRun = getRunState(task.id)}
        {@const isRun = runningTaskId === task.id}
        {@const cardStatus = isRun ? "running" : taskRun.status === "error" ? "error" : taskRun.status === "done" || task.lastItems.length > 0 ? "done" : "idle"}
        <div class="gf-side-card" class:active={task.id === activeTask?.id}>
          {#if editingTaskId === task.id}
            <input
              id={`flow-rename-${task.id}`}
              type="text"
              class="gf-side-rename"
              bind:value={editingTaskName}
              onkeydown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitRenameWorkflow();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  cancelRenameWorkflow();
                }
              }}
              onblur={commitRenameWorkflow}
            />
          {:else}
            <div class="gf-sc-head">
              <span class={`gf-sc-badge ${cardStatus}`}>
                {#if isRun}
                  <span class="gf-run-dot"></span>运行中
                {:else if cardStatus === "done"}
                  已完成
                {:else if cardStatus === "error"}
                  异常
                {:else}
                  待运行
                {/if}
              </span>
              <div class="gf-side-acts">
                <button type="button" class="gf-side-act" title="重命名" onclick={() => startRenameWorkflow(task)}>
                  <Pencil size={12} />
                </button>
                <button type="button" class="gf-side-act del" title="删除" onclick={() => deleteWorkflow(task.id)}>
                  <Trash2 size={12} />
                </button>
              </div>
            </div>
            <button type="button" class="gf-sc-body" onclick={() => openWorkflow(task.id)}>
              <strong class="gf-sc-title">{task.name}</strong>
              <span class="gf-sc-url"><Globe size={11} /><span>{domainOf(task.url) || "未设置网址"}</span></span>
              <span class="gf-sc-foot">
                <span>{task.lastItems.length > 0 ? `已抓 ${task.lastItems.length} 条` : "暂无结果"}</span>
                <span class="gf-sc-mode">{modeLabel(task.mode)}</span>
              </span>
            </button>
          {/if}
        </div>
      {/each}
    </div>
  </aside>

  <div class="gf-workspace" bind:this={workspaceEl}>
  {#if activeTask}
    <!-- Top Studio Bar -->
    <header class="gf-topbar">
      <div class="gf-tb-left">
        <input class="gf-flow-title" bind:value={activeTask.name} aria-label="流程名称" />
        <span class={`gf-status-pill ${activeRun.status}`}>
          {#if activeIsRunning}
            <LoaderCircle size={11} class="spin" />运行中
          {:else if activeRun.status === "error"}
            上次异常
          {:else if activeRun.status === "done" || activeTask.lastItems.length > 0}
            <CheckCircle2 size={11} />已完成
          {:else}
            待运行
          {/if}
        </span>
      </div>
      <div class="gf-tb-right">
        <button type="button" class="gf-btn ghost sm" onclick={resetWatermark} disabled={running}>
          <RotateCcw size={12} /><span>重置水位线</span>
        </button>
        {#if activeIsRunning}
          <button type="button" class="gf-btn danger sm" onclick={stopTask}>
            <Square size={11} fill="currentColor" /><span>停止</span>
          </button>
        {:else}
          <button type="button" class="gf-btn primary sm" onclick={runActiveTask} disabled={running}>
            <Play size={12} fill="currentColor" /><span>运行流程</span>
          </button>
        {/if}
        <button
          type="button"
          class="gf-btn ghost sm"
          class:is-on={aiPaneOpen}
          onclick={() => (aiPaneOpen = !aiPaneOpen)}
          title={aiPaneOpen ? "收起 AI 对话栏" : "展开 AI 对话栏"}
        >
          <Sparkles size={12} /><span>AI 助手</span>
        </button>
      </div>
    </header>

    <!-- 4-Quadrant Resizable Studio Layout -->
    <div class="gf-quads" class:is-dragging={draggingSplit}>
      <!-- TOP ROW: Captured Content (left) + Live Browser (right) -->
      <div class="gf-row-top" style={`flex: 0 0 ${(topRatio * 100).toFixed(2)}%`}>
        <!-- Top-Left: Captured Content -->
        <section class="gf-quad gf-quad-content" aria-label="抓取内容">
          <div class="gf-q-head">
            <span class="gf-q-title"><strong>抓取内容</strong><em>{filteredItems.length} 条</em></span>
            <div class="gf-q-acts">
              <label class="gf-chk sm"><input type="checkbox" bind:checked={onlyNew} /><span>NEW ({newCount})</span></label>
              <button type="button" class="gf-btn ghost xs" disabled={filteredItems.length === 0} onclick={copyMarkdown}>
                {#if copied === "md"}<Check size={11} />{:else}<Copy size={11} />{/if}<span>{copied === "md" ? "已复制" : "MD"}</span>
              </button>
              <button type="button" class="gf-btn ghost xs" disabled={filteredItems.length === 0} onclick={exportJson}>
                <Download size={11} /><span>JSON</span>
              </button>
            </div>
          </div>
          <div class="gf-content-list">
            {#if filteredItems.length === 0}
              <div class="gf-empty">暂无抓取内容。点击右上角「运行流程」后，所有提取到的标题、摘要、作者与统计会在这里完整展示。</div>
            {:else}
              {#each filteredItems as it (it.url)}
                <article class="gf-content-item">
                  <div class="gf-ci-top">
                    <span class={it.isNew ? "badge-new" : "badge-old"}>{it.isNew ? "NEW" : "已抓"}</span>
                    <button type="button" class="gf-ci-title" onclick={() => onopenurl?.(it.url)}>{it.title}</button>
                    <button type="button" class="gf-link-btn" title="外部打开" onclick={() => onopenurl?.(it.url)}>
                      <ExternalLink size={12} />
                    </button>
                  </div>
                  {#if it.summary}
                    <p class="gf-ci-summary">{it.summary}</p>
                  {/if}
                  <div class="gf-ci-meta">
                    <span>{domainOf(it.url)}</span>
                    {#if it.meta}<span>{it.meta}</span>{/if}
                    {#if it.stats}<span class="gf-ci-stats">{it.stats}</span>{/if}
                  </div>
                </article>
              {/each}
            {/if}
          </div>
        </section>

        <!-- Top-Right: Live WebView2 Browser -->
        <section class="gf-quad gf-quad-browser" aria-label="实时浏览器画面">
          <div class="gf-q-head">
            <span class="gf-q-title">
              <span class="gf-live-dot" class:on={browserPreviewOn}></span>
              <strong>实时浏览器</strong>
              <em class="gf-br-url" title={activeTask.url}>{domainOf(activeTask.url) || "未设置网址"}</em>
            </span>
            <div class="gf-q-acts">
              <button type="button" class="gf-btn ghost xs" onclick={refreshBrowserPreview} title="刷新/加载当前目标页">
                <RotateCcw size={11} />
              </button>
              <button type="button" class="gf-btn ghost xs" onclick={() => activeTask.url && onopenurl?.(activeTask.url)} title="外部浏览器打开">
                <ExternalLink size={11} />
              </button>
              <button type="button" class="gf-btn ghost xs" onclick={() => (browserPreviewOn = !browserPreviewOn)}>
                {browserPreviewOn ? "隐藏" : "显示"}
              </button>
            </div>
          </div>
          <div class="gf-browser-slot" bind:this={browserHostEl}>
            {#if !desktop}
              <div class="gf-empty">实时 Edge WebView2 画面仅在桌面端显示。</div>
            {:else if !browserPreviewOn}
              <div class="gf-empty">已隐藏实时浏览器画面，点击右上角「显示」恢复。</div>
            {:else}
              <div class="gf-empty">正在挂载实时 Edge WebView2 画面…</div>
            {/if}
          </div>
        </section>
      </div>

      <!-- Draggable Horizontal Splitter -->
      <div
        class="gf-h-splitter"
        role="separator"
        aria-orientation="horizontal"
        aria-label="上下拖动调整区域高度"
        onpointerdown={startVerticalResize}
      >
        <span class="gf-h-grip"></span>
      </div>

      <!-- BOTTOM ROW: Debug Console (left) + Node Canvas (right) -->
      <div class="gf-row-bottom">
        <!-- Bottom-Left: Debug Console -->
        <section class="gf-quad gf-quad-debug" aria-label="调试台">
          <div class="gf-drawer-tabs">
            <button type="button" class:active={debugTab === "trace"} onclick={() => (debugTab = "trace")}>
              执行轨迹 ({NODE_LIST.length})
            </button>
            <button type="button" class:active={debugTab === "apis"} onclick={() => (debugTab = "apis")}>
              接口嗅探 ({activeRun.apiTaps.length})
            </button>
            <button type="button" class:active={debugTab === "params"} onclick={() => (debugTab = "params")}>
              <SlidersHorizontal size={12} />节点参数
            </button>
          </div>
          <div class="gf-drawer-body">
            {#if debugTab === "trace"}
              <div class="gf-trace-logs">
                {#if activeRun.logs.length === 0}
                  <div class="gf-empty">暂无运行日志。</div>
                {:else}
                  {#each activeRun.logs.slice(0, 20) as log, idx (`${log.at}-${idx}`)}
                    <div class={`gf-log-row ${log.level}`}>
                      <code>{log.at}</code>
                      <span class="gf-log-node">{log.node}</span>
                      <span>{log.text}</span>
                    </div>
                  {/each}
                {/if}
              </div>
            {:else if debugTab === "apis"}
              {#if activeRun.apiTaps.length === 0}
                <div class="gf-empty">运行后自动捕获 XHR/Fetch JSON 接口。</div>
              {:else}
                <div class="gf-api-list">
                  {#each activeRun.apiTaps as api (`${api.method}-${api.url}`)}
                    <div class="gf-api-row">
                      <span class="badge-new">{api.method}</span>
                      <span class="gf-api-url" title={api.url}>{api.url}</span>
                      <button
                        type="button"
                        class="gf-cand-pill"
                        onclick={() => {
                          activeTask.mode = "api";
                          activeTask.apiUrl = api.url;
                          onnotify?.("已切换为「接口直采」模式");
                        }}
                      >
                        设为直采
                      </button>
                      <button
                        type="button"
                        class="gf-link-btn"
                        onclick={() => {
                          navigator.clipboard.writeText(api.url).catch(() => {});
                          onnotify?.("已复制接口 URL");
                        }}
                      >
                        <Copy size={11} />
                      </button>
                    </div>
                  {/each}
                </div>
              {/if}
            {:else}
              <div class="gf-params">
                {#if selectedNode === "entry"}
                  <div class="gf-mode-row">
                    <div class="gf-mode-pills">
                      {#each MODE_OPTIONS as opt (opt.id)}
                        <button
                          type="button"
                          class="gf-mode-pill"
                          class:active={activeTask.mode === opt.id}
                          onclick={() => (activeTask.mode = opt.id)}
                        >
                          {opt.label}
                        </button>
                      {/each}
                    </div>
                  </div>
                  <p class="gf-param-hint">浏览器模式共享侧边栏 <strong>LINUX DO</strong> 登录 Cookie；「零浏览器解析」直连 RSS / Atom / JSON。</p>
                {:else if selectedNode === "navigate"}
                  <label class="gf-field"><span>目标网址</span><input type="url" bind:value={activeTask.url} placeholder="https://linux.do/c/welfare/36" /></label>
                {:else if selectedNode === "loop"}
                  {#if activeTask.mode === "api"}
                    <label class="gf-field"><span>JSON API 接口地址（留空自动嗅探）</span><input type="url" bind:value={activeTask.apiUrl} placeholder="https://linux.do/c/welfare/36.json" /></label>
                  {:else if activeTask.mode === "paginate"}
                    <div class="gf-param-grid">
                      <label class="gf-field"><span>最多翻页轮次</span><input type="number" min="1" max="30" bind:value={activeTask.maxScrolls} /></label>
                      <label class="gf-field"><span>下一页选择器</span><input type="text" bind:value={activeTask.nextSelector} placeholder="a[rel='next']" /></label>
                      <label class="gf-field"><span>节流等待 (ms)</span><input type="number" min="600" max="8000" step="200" bind:value={activeTask.waitMs} /></label>
                      <label class="gf-field"><span>无新增停机</span><input type="number" min="1" max="6" bind:value={activeTask.stopNoNew} /></label>
                    </div>
                  {:else if activeTask.mode === "detail"}
                    <div class="gf-param-grid">
                      <label class="gf-field"><span>下钻上限</span><input type="number" min="1" max="20" bind:value={activeTask.detailLimit} /></label>
                      <label class="gf-field"><span>单页等待 (ms)</span><input type="number" min="600" max="8000" step="200" bind:value={activeTask.waitMs} /></label>
                    </div>
                  {:else if activeTask.mode === "direct"}
                    <p class="gf-param-hint">直连解析 RSS / Atom XML 或 JSON 列表。</p>
                  {:else}
                    <div class="gf-param-grid">
                      <label class="gf-field"><span>滚动次数</span><input type="number" min="1" max="30" bind:value={activeTask.maxScrolls} /></label>
                      <label class="gf-field"><span>步长 (px)</span><input type="number" min="300" max="4000" step="100" bind:value={activeTask.scrollStepPx} /></label>
                      <label class="gf-field"><span>等待 (ms)</span><input type="number" min="600" max="8000" step="200" bind:value={activeTask.waitMs} /></label>
                      <label class="gf-field"><span>无新增停机</span><input type="number" min="1" max="6" bind:value={activeTask.stopNoNew} /></label>
                    </div>
                  {/if}
                  {#if activeRun.pagination?.text}
                    <p class="gf-param-hint">检测到分页：<code>{activeRun.pagination.text}</code></p>
                  {/if}
                {:else if selectedNode === "extract"}
                  <div class="gf-param-grid">
                    <label class="gf-field"><span>CSS 选择器</span><input type="text" bind:value={activeTask.selector} placeholder=".topic-list-item / main" /></label>
                    <label class="gf-field"><span>包含关键词</span><input type="text" bind:value={activeTask.includeKeyword} placeholder="空格分隔" /></label>
                    <label class="gf-field"><span>排除关键词</span><input type="text" bind:value={activeTask.excludeKeyword} placeholder="空格分隔" /></label>
                  </div>
                  {#if activeRun.listCandidates.length > 0}
                    <div class="gf-cands">
                      <span class="gf-cands-label">蒸馏推荐：</span>
                      {#each activeRun.listCandidates as c (c.selector)}
                        <button type="button" class="gf-cand-pill" title={c.sampleTitle} onclick={() => { activeTask.selector = c.selector; onnotify?.(`已应用 ${c.selector}`); }}>
                          <code>{c.selector}</code><em>{c.count}</em>
                        </button>
                      {/each}
                    </div>
                  {/if}
                {:else}
                  <p class="gf-param-hint">已记录 <strong>{(activeTask.seenUrls || []).length}</strong> 条历史水位线 URL。</p>
                {/if}
              </div>
            {/if}
          </div>
        </section>

        <!-- Bottom-Right: Node Flow Canvas -->
        <section class="gf-quad gf-quad-canvas" aria-label="节点流程">
          <div class="gf-q-head">
            <span class="gf-q-title"><strong>节点流程</strong><em>{modeLabel(activeTask.mode)}</em></span>
            <span class="gf-q-hint">{activeRun.progressText || "点击节点调整参数"}</span>
          </div>
          <div class="gf-canvas compact">
            <div class="gf-graph compact">
              <button type="button" class="gf-node sm" class:selected={selectedNode === "entry"} class:running={activeRun.activeNode === "entry"} onclick={() => selectNode("entry")}>
                <span class="gf-node-ico blue"><Workflow size={13} /></span>
                <div class="gf-node-txt"><strong>入口与策略</strong><small>{modeLabel(activeTask.mode)}</small></div>
              </button>
              <div class="gf-edge short"></div>
              <button type="button" class="gf-node sm" class:selected={selectedNode === "navigate"} class:running={activeRun.activeNode === "navigate"} onclick={() => selectNode("navigate")}>
                <span class="gf-node-ico blue"><Globe size={13} /></span>
                <div class="gf-node-txt"><strong>打开目标页</strong><small>{domainOf(activeTask.url) || "未设置"}</small></div>
              </button>
              <div class="gf-edge short"></div>
              <div class="gf-loop-box compact" class:selected={selectedNode === "loop"} class:running={activeRun.activeNode === "loop"}>
                <button type="button" class="gf-loop-head" onclick={() => selectNode("loop")}>
                  <Repeat size={12} />
                  <strong>
                    {activeTask.mode === "paginate"
                      ? `分页 (${activeTask.maxScrolls})`
                      : activeTask.mode === "api"
                        ? "API 直采"
                        : activeTask.mode === "detail"
                          ? `下钻 (${activeTask.detailLimit || 5})`
                          : activeTask.mode === "direct"
                            ? "直连解析"
                            : `滚动 (${activeTask.maxScrolls})`}
                  </strong>
                </button>
                <div class="gf-loop-inner">
                  <button type="button" class="gf-node sm" class:selected={selectedNode === "extract"} class:running={activeRun.activeNode === "extract"} onclick={() => selectNode("extract")}>
                    <span class="gf-node-ico green"><Database size={13} /></span>
                    <div class="gf-node-txt"><strong>提取</strong><small>{activeTask.selector || "自动"}</small></div>
                  </button>
                  <div class="gf-edge short"></div>
                  <button type="button" class="gf-node sm" class:selected={selectedNode === "output"} class:running={activeRun.activeNode === "output"} onclick={() => selectNode("output")}>
                    <span class="gf-node-ico purple"><Layers size={13} /></span>
                    <div class="gf-node-txt"><strong>输出</strong><small>{activeTask.lastItems.length} 条</small></div>
                  </button>
                </div>
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>
  {/if}
  </div>

  {#if aiPaneOpen}
    <aside class="gf-ai-pane" aria-label="AI 流水线助手">
      <div class="gf-ai-head">
        <span class="gf-ai-ico"><Sparkles size={14} /></span>
        <div class="gf-ai-title">
          <strong>AI 流水线助手</strong>
          <small>自动建流程 · 选策略 · 调参数</small>
        </div>
      </div>

      <div class="gf-ai-msgs">
        {#if aiMessages.length === 0}
          <div class="gf-ai-empty">
            <p>直接告诉我你想抓取什么网站、要不要用 API / 翻页 / 下钻详情，我会帮你自动创建左侧流程并配好参数。</p>
            <div class="gf-ai-presets">
              <button type="button" onclick={() => generateWorkflowWithAi("帮我抓 LINUX DO 福利板块，用 API 直采，只要包含 claude 的")}>
                LINUX DO 福利板块 · API 直采
              </button>
              <button type="button" onclick={() => generateWorkflowWithAi("抓 Hacker News 前 3 页，顺便进前 5 篇看摘要")}>
                Hacker News · 分页/下钻摘要
              </button>
              <button type="button" onclick={() => generateWorkflowWithAi("抓 Hugging Face 每日论文，滚动 4 次")}>
                HF Papers · 滚动采集 4 次
              </button>
            </div>
          </div>
        {:else}
          {#each aiMessages as msg (msg.id)}
            <div class={`gf-ai-msg ${msg.role}`}>
              <div class="gf-ai-bubble">{msg.text}</div>
              {#if msg.role === "assistant" && msg.taskId}
                <button type="button" class="gf-ai-created" onclick={() => openWorkflow(msg.taskId)}>
                  <div class="gf-ai-cr-top">
                    <strong>{msg.taskName}</strong>
                    <span class="badge-new">{msg.mode}</span>
                  </div>
                  <small>{domainOf(msg.url)} · 由 {msg.source} 生成（点击定位）</small>
                </button>
              {/if}
            </div>
          {/each}
          {#if aiGenerating}
            <div class="gf-ai-msg assistant">
              <div class="gf-ai-bubble loading"><LoaderCircle size={12} class="spin" /><span>正在设计流水线并选择策略…</span></div>
            </div>
          {/if}
        {/if}
      </div>

      <form class="gf-ai-form" onsubmit={(e) => { e.preventDefault(); generateWorkflowWithAi(); }}>
        <textarea
          bind:value={nlPrompt}
          rows="3"
          placeholder="描述你想抓取的目标与方式，Enter 生成流程（Shift+Enter 换行）…"
          disabled={aiGenerating}
          onkeydown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              generateWorkflowWithAi();
            }
          }}
        ></textarea>
        <div class="gf-ai-form-foot">
          <div class="gf-ai-model-wrap">
            <button
              type="button"
              class="gf-model-trigger"
              onclick={() => (modelMenuOpen = !modelMenuOpen)}
              title="切换模型（与 AI 页实时同步）"
            >
              <span class="gf-model-dot"></span>
              <span class="gf-model-txt">{activeModelDisplay}</span>
              <ChevronUp size={12} />
            </button>
            {#if modelMenuOpen}
              <div class="gf-model-menu" role="listbox" aria-label="选择模型">
                {#each aiStore.providers as prov (prov.id)}
                  <div class="gf-mm-group">{prov.name || "未命名供应商"}</div>
                  {#each [...new Set([...(prov.models || []), ...(prov.id === aiStore.activeProviderId ? [currentProvider?.activeModel] : [])])].filter(Boolean) as modelId (modelId)}
                    {@const isSel = prov.id === aiStore.activeProviderId && currentProvider?.activeModel === modelId}
                    <button
                      type="button"
                      role="option"
                      aria-selected={isSel}
                      class="gf-mm-item"
                      class:active={isSel}
                      onclick={() => selectAiModel(prov.id, modelId)}
                    >
                      <span>{modelId}</span>
                      {#if isSel}<Check size={12} />{/if}
                    </button>
                  {/each}
                {/each}
              </div>
            {/if}
            {#if onopenconfig}
              <button type="button" class="gf-ai-cfg-btn" onclick={onopenconfig} title="打开 AI 模型设置">
                <SlidersHorizontal size={11} />
              </button>
            {/if}
          </div>
          <button type="submit" class="gf-btn primary sm" disabled={aiGenerating || !nlPrompt.trim()}>
            {#if aiGenerating}<LoaderCircle size={12} class="spin" /><span>生成中…</span>{:else}<Sparkles size={12} /><span>生成流程</span>{/if}
          </button>
        </div>
      </form>
    </aside>
  {/if}
</section>

<style>
  .gf-shell {
    height: 100%;
    min-height: 0;
    display: grid;
    grid-template-columns: 268px minmax(0, 1fr) 316px;
    background: #141722;
    color: #e2e8f0;
    overflow: hidden;
  }
  .gf-shell.ai-closed {
    grid-template-columns: 268px minmax(0, 1fr);
  }
  .gf-sidebar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 12px;
    background: #171a26;
    border-right: 1px solid #262b3d;
    min-width: 0;
    overflow-y: auto;
  }
  .gf-side-add {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 34px;
    border-radius: 8px;
    background: #3b82f6;
    color: #fff;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    flex-shrink: 0;
  }
  .gf-side-label {
    padding: 2px 4px 0;
    font-size: 11px;
    font-weight: 600;
    color: #64748b;
  }
  .gf-side-list {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
  .gf-side-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 9px 10px 10px;
    border-radius: 10px;
    background: #1c2030;
    border: 1px solid #292f44;
    transition: border-color 140ms ease, background 140ms ease, box-shadow 140ms ease;
  }
  .gf-side-card:hover {
    background: #202538;
    border-color: #3a4361;
  }
  .gf-side-card.active {
    background: rgba(59, 130, 246, 0.12);
    border-color: rgba(96, 165, 250, 0.55);
    box-shadow: 0 0 0 1px rgba(96, 165, 250, 0.2);
  }
  .gf-sc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .gf-sc-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 600;
    background: rgba(148, 163, 184, 0.14);
    color: #94a3b8;
    white-space: nowrap;
  }
  .gf-sc-badge.running { background: rgba(59, 130, 246, 0.2); color: #60a5fa; }
  .gf-sc-badge.done { background: rgba(16, 185, 129, 0.16); color: #34d399; }
  .gf-sc-badge.error { background: rgba(239, 68, 68, 0.18); color: #f87171; }
  .gf-sc-body {
    width: 100%;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    text-align: left;
    cursor: pointer;
    color: #e2e8f0;
  }
  .gf-sc-title {
    display: block;
    font-size: 13px;
    font-weight: 600;
    line-height: 1.35;
    color: #f1f5f9;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .gf-sc-url {
    display: flex;
    align-items: flex-start;
    gap: 5px;
    font-size: 11px;
    line-height: 1.35;
    color: #94a3b8;
    overflow-wrap: anywhere;
  }
  .gf-sc-url :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
  }
  .gf-sc-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid rgba(148, 163, 184, 0.12);
    font-size: 11px;
    color: #94a3b8;
  }
  .gf-run-dot { width: 6px; height: 6px; border-radius: 50%; background: #34d399; display: inline-block; }
  .gf-side-acts { display: flex; flex: 0 0 auto; align-items: center; gap: 2px; }
  .gf-side-act {
    width: 22px;
    height: 22px;
    border-radius: 5px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #94a3b8;
    cursor: pointer;
  }
  .gf-side-act:hover { background: #141722; color: #f1f5f9; }
  .gf-side-act.del:hover { color: #f87171; }
  .gf-side-rename {
    width: 100%;
    min-width: 0;
    padding: 6px 8px;
    font-size: 12.5px;
    border-radius: 6px;
    border: 1px solid #60a5fa;
    background: #141722;
    color: #f1f5f9;
    outline: none;
  }
  .gf-workspace {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .gf-topbar {
    height: 48px;
    padding: 0 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border-bottom: 1px solid #262b3d;
    background: #191d2b;
    flex-shrink: 0;
  }
  .gf-tb-left, .gf-tb-right {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .gf-flow-title {
    width: 190px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    padding: 3px 6px;
    color: #f1f5f9;
    font-size: 13.5px;
    font-weight: 600;
    outline: none;
  }
  .gf-flow-title:focus { border-color: #3b425a; background: #141722; }
  .gf-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(148, 163, 184, 0.14);
    color: #94a3b8;
    white-space: nowrap;
  }
  .gf-status-pill.done { background: rgba(16, 185, 129, 0.16); color: #34d399; }
  .gf-status-pill.running { background: rgba(59, 130, 246, 0.2); color: #60a5fa; }
  .gf-status-pill.error { background: rgba(239, 68, 68, 0.18); color: #f87171; }
  .gf-btn.ghost.is-on {
    border-color: rgba(96, 165, 250, 0.55);
    color: #93c5fd;
    background: rgba(59, 130, 246, 0.14);
  }
  .gf-ai-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: #171a26;
    border-left: 1px solid #262b3d;
    overflow: hidden;
  }
  .gf-ai-head {
    height: 48px;
    padding: 0 14px;
    display: flex;
    align-items: center;
    gap: 9px;
    border-bottom: 1px solid #262b3d;
    flex-shrink: 0;
  }
  .gf-ai-ico {
    width: 28px;
    height: 28px;
    border-radius: 8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: rgba(59, 130, 246, 0.18);
    color: #60a5fa;
    flex-shrink: 0;
  }
  .gf-ai-title { display: flex; flex-direction: column; gap: 1px; min-width: 0; }
  .gf-ai-title strong { font-size: 13px; font-weight: 600; color: #f1f5f9; }
  .gf-ai-title small { font-size: 10.5px; color: #64748b; }
  .gf-ai-msgs {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .gf-ai-empty p {
    margin: 0 0 12px;
    font-size: 12px;
    line-height: 1.6;
    color: #94a3b8;
  }
  .gf-ai-presets {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .gf-ai-presets button {
    text-align: left;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid #2b3146;
    background: #1c2030;
    color: #cbd5e1;
    font-size: 12px;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease;
  }
  .gf-ai-presets button:hover {
    border-color: rgba(96, 165, 250, 0.5);
    background: rgba(59, 130, 246, 0.12);
    color: #fff;
  }
  .gf-ai-msg { display: flex; flex-direction: column; gap: 6px; }
  .gf-ai-msg.user { align-items: flex-end; }
  .gf-ai-msg.assistant { align-items: flex-start; }
  .gf-ai-bubble {
    max-width: 92%;
    padding: 8px 11px;
    border-radius: 10px;
    font-size: 12px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .gf-ai-msg.user .gf-ai-bubble {
    background: rgba(59, 130, 246, 0.22);
    border: 1px solid rgba(96, 165, 250, 0.35);
    color: #f1f5f9;
  }
  .gf-ai-msg.assistant .gf-ai-bubble {
    background: #1c2030;
    border: 1px solid #292f44;
    color: #cbd5e1;
  }
  .gf-ai-bubble.loading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: #93c5fd;
  }
  .gf-ai-created {
    width: 100%;
    text-align: left;
    padding: 9px 10px;
    border-radius: 9px;
    border: 1px solid rgba(16, 185, 129, 0.38);
    background: rgba(16, 185, 129, 0.08);
    display: flex;
    flex-direction: column;
    gap: 4px;
    cursor: pointer;
  }
  .gf-ai-created:hover {
    background: rgba(16, 185, 129, 0.14);
    border-color: rgba(16, 185, 129, 0.6);
  }
  .gf-ai-cr-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .gf-ai-cr-top strong {
    font-size: 12.5px;
    color: #f1f5f9;
    overflow-wrap: anywhere;
  }
  .gf-ai-created small {
    font-size: 10.5px;
    color: #94a3b8;
  }
  .gf-ai-form {
    padding: 10px 12px 12px;
    border-top: 1px solid #262b3d;
    display: flex;
    flex-direction: column;
    gap: 8px;
    flex-shrink: 0;
  }
  .gf-ai-form textarea {
    width: 100%;
    resize: none;
    border-radius: 8px;
    border: 1px solid #2e344b;
    background: #141722;
    color: #f1f5f9;
    font-size: 12px;
    line-height: 1.45;
    padding: 8px 10px;
    outline: none;
    font-family: inherit;
  }
  .gf-ai-form textarea:focus { border-color: #60a5fa; }
  .gf-ai-form-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 10.5px;
    color: #64748b;
  }
  .gf-ai-model-wrap {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    flex: 1;
  }
  .gf-model-trigger {
    min-width: 0;
    flex: 1;
    height: 29px;
    padding: 0 8px;
    border-radius: 7px;
    border: 1px solid #2e344b;
    background: #141722;
    color: #e2e8f0;
    font-size: 11.5px;
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    transition: border-color 140ms ease, background 140ms ease;
  }
  .gf-model-trigger:hover {
    border-color: rgba(96, 165, 250, 0.55);
    background: #191d2b;
  }
  .gf-model-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #34d399;
    flex-shrink: 0;
  }
  .gf-model-txt {
    flex: 1;
    min-width: 0;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gf-model-menu {
    position: absolute;
    left: 0;
    right: 0;
    bottom: calc(100% + 6px);
    max-height: 240px;
    overflow-y: auto;
    padding: 5px;
    border-radius: 10px;
    border: 1px solid #30364c;
    background: #1b2030;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.52);
    z-index: 40;
  }
  .gf-mm-group {
    padding: 5px 8px 3px;
    font-size: 10px;
    font-weight: 600;
    color: #64748b;
    letter-spacing: 0.02em;
  }
  .gf-mm-item {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 6px;
    font-size: 11.5px;
    color: #cbd5e1;
    text-align: left;
    cursor: pointer;
  }
  .gf-mm-item:hover { background: #262d43; color: #fff; }
  .gf-mm-item.active { background: rgba(59, 130, 246, 0.2); color: #93c5fd; font-weight: 600; }
  .gf-btn.xs { height: 24px; padding: 0 7px; font-size: 11px; gap: 4px; }
  /* 4-Quadrant Resizable Studio Layout */
  .gf-quads {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .gf-quads.is-dragging { user-select: none; }
  .gf-row-top {
    min-height: 180px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    overflow: hidden;
  }
  .gf-row-bottom {
    flex: 1;
    min-height: 150px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    overflow: hidden;
  }
  .gf-quad {
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: #141722;
  }
  .gf-quad-content, .gf-quad-debug {
    border-right: 1px solid #262b3d;
  }
  .gf-q-head {
    height: 36px;
    padding: 0 11px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    background: #181c29;
    border-bottom: 1px solid #252a3b;
    flex-shrink: 0;
  }
  .gf-q-title {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-size: 12px;
    color: #f1f5f9;
  }
  .gf-q-title strong { font-weight: 600; white-space: nowrap; }
  .gf-q-title em {
    font-style: normal;
    font-size: 11px;
    color: #64748b;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gf-q-hint { font-size: 11px; color: #64748b; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gf-q-acts { display: flex; align-items: center; gap: 5px; flex-shrink: 0; }
  .gf-live-dot { width: 7px; height: 7px; border-radius: 50%; background: #475569; flex-shrink: 0; }
  .gf-live-dot.on { background: #34d399; box-shadow: 0 0 0 3px rgba(52, 211, 153, 0.18); }
  .gf-br-url { max-width: 180px; }
  .gf-chk.sm { font-size: 11px; gap: 4px; }
  .gf-content-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 11px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .gf-content-item {
    padding: 9px 11px;
    border-radius: 9px;
    border: 1px solid #262b3d;
    background: #1a1e2c;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .gf-content-item:hover { border-color: #3a4361; }
  .gf-ci-top {
    display: flex;
    align-items: flex-start;
    gap: 7px;
  }
  .gf-ci-title {
    flex: 1;
    min-width: 0;
    text-align: left;
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.4;
    color: #f1f5f9;
    cursor: pointer;
    overflow-wrap: anywhere;
  }
  .gf-ci-title:hover { color: #93c5fd; }
  .gf-ci-summary {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.5;
    color: #94a3b8;
    overflow-wrap: anywhere;
  }
  .gf-ci-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    font-size: 10.5px;
    color: #64748b;
  }
  .gf-ci-stats { color: #34d399; }
  .gf-browser-slot {
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: #11131b;
    overflow: hidden;
  }
  .gf-h-splitter {
    height: 8px;
    background: #181c29;
    border-top: 1px solid #262b3d;
    border-bottom: 1px solid #262b3d;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: ns-resize;
    flex-shrink: 0;
  }
  .gf-h-splitter:hover, .gf-quads.is-dragging .gf-h-splitter {
    background: rgba(59, 130, 246, 0.16);
  }
  .gf-h-grip {
    width: 38px;
    height: 3px;
    border-radius: 999px;
    background: #475569;
  }
  .gf-canvas.compact {
    min-height: 0;
    padding: 16px;
    align-items: center;
    justify-content: flex-start;
  }
  .gf-graph.compact { gap: 0; }
  .gf-node.sm { min-width: 112px; padding: 8px 9px; gap: 7px; }
  .gf-node.sm .gf-node-txt strong { font-size: 11.5px; }
  .gf-node.sm .gf-node-txt small { font-size: 10px; max-width: 88px; }
  .gf-loop-box.compact { padding: 7px 9px 9px; gap: 7px; }
  .gf-api-list { display: flex; flex-direction: column; gap: 6px; }
  .gf-api-row {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 5px 8px;
    border-radius: 7px;
    border: 1px solid #262b3d;
    background: #141722;
  }
  .gf-api-url {
    flex: 1;
    min-width: 0;
    font-size: 11px;
    color: #cbd5e1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gf-ai-cfg-btn {
    width: 27px;
    height: 27px;
    border-radius: 6px;
    border: 1px solid #2e344b;
    background: #141722;
    color: #94a3b8;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
  }
  .gf-ai-cfg-btn:hover { color: #93c5fd; border-color: #60a5fa; }
  .gf-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 32px;
    padding: 0 12px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 500;
    border: 1px solid #2e344b;
    cursor: pointer;
    white-space: nowrap;
  }
  .gf-btn.sm { height: 29px; padding: 0 10px; }
  .gf-btn.primary { background: #3b82f6; border-color: #3b82f6; color: #fff; }
  .gf-btn.danger { background: rgba(239, 68, 68, 0.16); border-color: rgba(239, 68, 68, 0.45); color: #f87171; }
  .gf-btn.ghost { background: #202536; color: #e2e8f0; }
  .gf-btn:disabled { opacity: 0.5; cursor: not-allowed; }
  /* Signature dot-grid canvas */
  .gf-canvas {
    position: relative;
    flex: 1;
    min-height: 220px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: auto;
    padding: 36px 28px 56px;
    background-color: #141722;
    background-image: radial-gradient(#2c3246 1.2px, transparent 1.2px);
    background-size: 20px 20px;
  }
  .gf-graph {
    display: flex;
    align-items: center;
    gap: 0;
  }
  .gf-node {
    min-width: 176px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 11px 13px;
    border-radius: 10px;
    border: 1px solid #30364c;
    background: #1c2030;
    color: #e2e8f0;
    text-align: left;
    cursor: pointer;
    position: relative;
    transition: border-color 150ms ease, box-shadow 150ms ease;
  }
  .gf-node:hover { border-color: #4f5b80; }
  .gf-node.selected {
    border-color: #60a5fa;
    box-shadow: 0 0 0 2px rgba(96, 165, 250, 0.22);
  }
  .gf-node.running {
    border-color: #34d399;
    box-shadow: 0 0 0 2px rgba(52, 211, 153, 0.24);
  }
  .gf-node-ico {
    width: 28px;
    height: 28px;
    border-radius: 7px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  .gf-node-ico.blue { background: rgba(59, 130, 246, 0.16); color: #60a5fa; }
  .gf-node-ico.green { background: rgba(16, 185, 129, 0.16); color: #34d399; }
  .gf-node-ico.purple { background: rgba(139, 92, 246, 0.18); color: #a78bfa; }
  .gf-node-txt { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .gf-node-txt strong { font-size: 12.5px; font-weight: 600; white-space: nowrap; }
  .gf-node-txt small { font-size: 11px; color: #94a3b8; max-width: 140px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .gf-edge {
    width: 26px;
    height: 2px;
    background: #475569;
    flex-shrink: 0;
  }
  .gf-edge.short { width: 18px; }
  /* Loop Container */
  .gf-loop-box {
    border: 1px solid #3c4362;
    border-radius: 14px;
    background: rgba(30, 35, 56, 0.72);
    padding: 10px 14px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .gf-loop-box.selected { border-color: #818cf8; box-shadow: 0 0 0 2px rgba(129, 140, 248, 0.2); }
  .gf-loop-box.running { border-color: #34d399; }
  .gf-loop-head {
    display: flex;
    align-items: center;
    gap: 7px;
    color: #c4b5fd;
    font-size: 12px;
    cursor: pointer;
    text-align: left;
  }
  .gf-loop-sub { font-size: 11px; color: #94a3b8; }
  .gf-loop-ms { margin-left: auto; font-size: 11px; color: #34d399; }
  .gf-loop-inner { display: flex; align-items: center; }
  .gf-debug-pill {
    position: absolute;
    bottom: 12px;
    left: 50%;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 14px;
    border-radius: 999px;
    border: 1px solid #30364c;
    background: #1c2030;
    color: #cbd5e1;
    font-size: 11.5px;
    cursor: pointer;
  }
  /* Bottom Debug Drawer */
  .gf-drawer {
    height: 250px;
    border-top: 1px solid #2b3146;
    background: #181c29;
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }
  .gf-drawer-tabs {
    height: 36px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    gap: 6px;
    border-bottom: 1px solid #252a3b;
  }
  .gf-drawer-tabs button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px;
    border-radius: 6px;
    font-size: 11.5px;
    color: #94a3b8;
    cursor: pointer;
  }
  .gf-drawer-tabs button.active {
    background: rgba(59, 130, 246, 0.18);
    color: #93c5fd;
  }
  .gf-drawer-status {
    margin-left: auto;
    font-size: 11px;
    color: #64748b;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gf-drawer-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 10px 14px;
  }
  .gf-trace-logs { display: flex; flex-direction: column; gap: 4px; font-size: 11.5px; }
  .gf-log-row { display: flex; gap: 8px; color: #cbd5e1; }
  .gf-log-row.ok { color: #34d399; }
  .gf-log-row.warn { color: #fbbf24; }
  .gf-log-row.err { color: #f87171; }
  .gf-log-row code { color: #64748b; font-size: 11px; }
  .gf-log-node {
    padding: 0 5px;
    border-radius: 4px;
    background: #23283b;
    color: #93c5fd;
    font-size: 10.5px;
  }
  .gf-ds-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
  }
  .gf-ds-btns { display: flex; gap: 6px; }
  .gf-chk { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: #94a3b8; cursor: pointer; }
  .gf-cands {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
  }
  .gf-cands-label { font-size: 11px; color: #64748b; }
  .gf-cand-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border-radius: 6px;
    border: 1px solid #30364c;
    background: #141722;
    color: #93c5fd;
    font-size: 11px;
    cursor: pointer;
  }
  .gf-cand-pill:hover { border-color: #60a5fa; background: rgba(59, 130, 246, 0.14); }
  .gf-cand-pill em { font-style: normal; color: #34d399; font-size: 10px; }
  .gf-sc-mode { color: #93c5fd; font-weight: 500; }
  .gf-api-acts { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  .gf-mode-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 10px; }
  .gf-mode-label { font-size: 12px; color: #94a3b8; }
  .gf-mode-pills { display: flex; flex-wrap: wrap; gap: 6px; }
  .gf-mode-pill {
    padding: 5px 11px;
    border-radius: 999px;
    font-size: 12px;
    border: 1px solid #30364c;
    background: #141722;
    color: #cbd5e1;
    cursor: pointer;
  }
  .gf-mode-pill:hover { border-color: #4f5b80; }
  .gf-mode-pill.active {
    background: rgba(59, 130, 246, 0.2);
    border-color: #60a5fa;
    color: #fff;
    font-weight: 600;
  }
  .badge-new, .badge-old { padding: 1px 6px; border-radius: 999px; font-size: 10px; font-weight: 700; }
  .badge-new { background: rgba(16, 185, 129, 0.16); color: #34d399; }
  .badge-old { background: #23283b; color: #94a3b8; }
  .gf-link-btn { color: #94a3b8; cursor: pointer; }
  .gf-link-btn:hover { color: #60a5fa; }
  .gf-params { max-width: 820px; }
  .gf-param-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; }
  .gf-field { display: flex; flex-direction: column; gap: 4px; font-size: 11.5px; color: #94a3b8; }
  .gf-field input {
    height: 32px;
    padding: 0 10px;
    border-radius: 7px;
    border: 1px solid #2e344b;
    background: #141722;
    color: #f1f5f9;
    font-size: 12.5px;
    outline: none;
  }
  .gf-param-hint { font-size: 12.5px; color: #94a3b8; line-height: 1.6; }
  .gf-empty { padding: 20px; text-align: center; font-size: 12px; color: #64748b; }
</style>
