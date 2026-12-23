<script>
  import { onMount, tick } from "svelte";
  import {
    AlertTriangle,
    ArrowUpRight,
    BookOpen,
    Clock3,
    Command,
    ExternalLink,
    Grid2X2,
    Languages,
    LayoutGrid,
    Moon,
    PanelLeft,
    RefreshCw,
    RotateCcw,
    Rows3,
    Search,
    Settings2,
    SlidersHorizontal,
    Sparkles,
    Star,
    Sun,
    Trash2,
    Video,
    Workflow,
    X,
  } from "lucide-svelte";
  import { command, dataReady, desktop, errorMessage, subscribeToLibrary } from "./lib/api.js";
  import { loadAiStore, saveAiStore } from "./lib/ai-config.js";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import BilibiliRank from "./lib/components/BilibiliRank.svelte";
  import EntryList from "./lib/components/EntryList.svelte";
  import Reader from "./lib/components/Reader.svelte";
  import AddSubscriptionDialog from "./lib/components/AddSubscriptionDialog.svelte";
  import DeleteDialog from "./lib/components/DeleteDialog.svelte";
  import SettingsDialog from "./lib/components/SettingsDialog.svelte";
  import Toast from "./lib/components/ui/Toast.svelte";
  import Overview from "./lib/components/Overview.svelte";
  import AiSummary from "./lib/components/AiSummary.svelte";
  import AutomationPage from "./lib/components/AutomationPage.svelte";
  import AiDockPanel from "./lib/components/AiDockPanel.svelte";
  import LinuxdoWeb from "./lib/components/LinuxdoWeb.svelte";
  import EmbeddedSiteWeb from "./lib/components/EmbeddedSiteWeb.svelte";
  import StarredPage from "./lib/components/StarredPage.svelte";
  import { getCurrentHfPapersWeekUrl, isBookmarked, loadBookmarks, removeBookmarkById, toggleBookmark, updateBookmarkMeta } from "./lib/bookmarks.js";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import { createCard, loadOverview, saveOverview } from "./lib/overview.js";

  const views = [
    { id: "all", label: "全部内容", icon: BookOpen },
    { id: "bilibili-rank", label: "B站涨粉榜", icon: Video },
    { id: "starred", label: "收藏", icon: Star },
    { id: "later", label: "稍后看", icon: Clock3 },
  ];

  let library = $state({
    subscriptions: [],
    counts: { all: 0, unread: 0, starred: 0, later: 0 },
  });
  let entries = $state([]);
  let selectedEntry = $state(null);
  let embedEntry = $state(null);
  let activeView = $state("all");
  let subscriptionId = $state(null);
  let search = $state("");
  let mediaType = $state("");
  let topic = $state("");
  let cursor = $state(null);
  let hasMore = $state(false);
  let loading = $state(false);
  let loadingMore = $state(false);
  let refreshing = $state(false);
  let detailLoading = $state(false);
  let error = $state("");
  let toast = $state("");
  let modal = $state("");
  let busy = $state(false);
  let addKind = $state("rss");
  let addGithubMode = $state("releases");
  let addMode = $state("catalog");
  let addUrl = $state("");
  let addTitle = $state("");
  let addFolder = $state("");
  let rsshubUrl = $state(localStorage.getItem("mudu-rsshub-url") || "https://rsshub.app");
  let newsnowUrl = $state(localStorage.getItem("mudu-newsnow-url") || "https://newsnow.busiyi.world");
  let allowPrivateNetwork = $state(false);
  let linkOnly = $state(false);
  let formError = $state("");
  let pendingDelete = $state(null);
  let appInfo = $state(null);
  let themeDark = $state(document.documentElement.classList.contains("dark"));
  let overviewLayout = $state(loadOverview());
  let overviewRevision = $state(0);
  let sidebarOpen = $state(true);
  let aiDockOpen = $state(false);
  let aiStore = $state(loadAiStore());

  const isAiFloating =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("dock") === "ai";

  function readFloatingContext() {
    try {
      return JSON.parse(localStorage.getItem("mudu-ai-floating-ctx") || "{}") || {};
    } catch {
      return {};
    }
  }
  let floatingCtx = $state(readFloatingContext());
  let settingsTab = $state("ai");

  let dbSettingsLoaded = $state(false);
  let lastSyncedAiStore = "";

  function isPlaceholderAiStore(raw) {
    if (!raw || typeof raw !== "string") return true;
    try {
      const parsed = JSON.parse(raw);
      const list = Array.isArray(parsed?.providers) ? parsed.providers : [];
      if (list.length === 0) return true;
      if (list.length > 1) return false;
      const p = list[0] || {};
      return (
        !String(p.apiKey || "").trim() &&
        p.name === "OpenAI" &&
        String(p.baseUrl || "").replace(/\/+$/, "") === "https://api.openai.com/v1" &&
        p.activeModel === "gpt-4o-mini" &&
        !String(p.systemPrompt || "").trim()
      );
    } catch {
      return true;
    }
  }

  $effect(() => {
    const serialized = JSON.stringify(aiStore);
    if (desktop && !isAiFloating) {
      if (!dbSettingsLoaded) return;
      saveAiStore(aiStore);
      if (serialized !== lastSyncedAiStore) {
        lastSyncedAiStore = serialized;
        command("set_app_setting", {
          key: "mudu-ai-store-v1",
          value: serialized,
        }).catch(() => {});
      }
    } else {
      saveAiStore(aiStore);
    }
  });
  let importInput = $state(/** @type {HTMLInputElement | null} */ (null));
  let requestVersion = 0;
  let detailVersion = 0;
  let searchTimer;
  let toastTimer;
  let lastProgressAt = 0;
  let activeSource = $derived(
    library.subscriptions.find((source) => source.id === subscriptionId),
  );
  const BUILTIN_WEB_TOPICS = new Set(["LINUX DO", "HF Papers"]);
  let topicGroups = $derived([
    ...new Set(
      library.subscriptions
        .map((source) => source.folder || "我的订阅")
        .filter((folder) => !BUILTIN_WEB_TOPICS.has(folder)),
    ),
  ]);
  const hfPapersHomeUrl = getCurrentHfPapersWeekUrl();
  let webBookmarks = $state(loadBookmarks());
  $effect(() => {
    if (desktop && !isAiFloating && dbSettingsLoaded) {
      command("set_app_setting", {
        key: "mudu-web-bookmarks-v1",
        value: JSON.stringify(webBookmarks),
      }).catch(() => {});
    }
  });
  let starredArticles = $state([]);
  async function loadStarredArticles() {
    if (!dataReady) return;
    try {
      const result = await command("list_entries", {
        query: { view: "starred", order: "latest" },
      });
      starredArticles = Array.isArray(result?.items) ? result.items : [];
    } catch {}
  }
  async function enrichBookmark(url) {
    if (!desktop || !url) return;
    try {
      const meta = await command("fetch_url_preview", { url });
      if (meta) {
        webBookmarks = updateBookmarkMeta(webBookmarks, url, meta);
      }
    } catch {}
  }
  function handleAddBookmark(entry) {
    if (isBookmarked(webBookmarks, entry.url)) {
      notify("该网址已在收藏中");
      return;
    }
    const res = toggleBookmark(webBookmarks, entry);
    webBookmarks = res.list;
    notify("已加入网页收藏");
    enrichBookmark(entry.url);
  }
  function handleToggleBookmark(entry) {
    const res = toggleBookmark(webBookmarks, entry);
    webBookmarks = res.list;
    notify(res.added ? "已加入网页收藏" : "已从网页收藏移除");
    if (res.added) {
      enrichBookmark(entry.url);
    }
  }
  function openBookmarkedPage(bm) {
    selectedEntry = null;
    embedEntry = {
      id: 0,
      title: bm.title,
      url: bm.url,
      linkOnly: true,
      isBookmark: true,
    };
  }
  function handleRemoveBookmark(id) {
    webBookmarks = removeBookmarkById(webBookmarks, id);
  }
  async function handleUnstarArticle(id) {
    try {
      await command("update_entry_state", { id, patch: { starred: false } });
      starredArticles = starredArticles.filter((item) => item.id !== id);
      if (selectedEntry?.id === id) selectedEntry = { ...selectedEntry, starred: false };
      entries = entries.map((entry) => (entry.id === id ? { ...entry, starred: false } : entry));
      await loadLibrary();
    } catch (cause) {
      notify(errorMessage(cause));
    }
  }
  function changeTopTopic(value) {
    topic = value;
    if (BUILTIN_WEB_TOPICS.has(value)) {
      selectedEntry = null;
      embedEntry = null;
      detailVersion++;
    }
    if (subscriptionId) selectView(activeView, null, value);
  }
  let feedMode = $state("all");
  let days = $state(0);
  let order = $state("latest");
  let columns = $state("list");
  let showEnglish = $state(
    typeof localStorage !== "undefined"
      ? localStorage.getItem("mudu-show-english") !== "0"
      : true,
  );
  let topSearchOpen = $state(false);
  let topOptionsOpen = $state(false);
  let failureBannerDismissed = $state(false);
  let commandPaletteOpen = $state(false);
  let topSearchInput = $state(null);
  let topControlsEl = $state(null);
  let appShellEl = $state(null);
  let resizing = $state(false);
  let readerRatio = $state(
    typeof localStorage !== "undefined"
      ? Math.min(84, Math.max(35, Number(localStorage.getItem("mudu-reader-ratio")) || 72))
      : 72,
  );
  function startResize(event) {
    if (!appShellEl) return;
    event.preventDefault();
    resizing = true;
    const target = event.currentTarget;
    target.setPointerCapture?.(event.pointerId);
    const onMove = (e) => {
      if (!appShellEl) return;
      const rect = appShellEl.getBoundingClientRect();
      if (rect.width <= 0) return;
      const rightPx = rect.right - e.clientX;
      const pct = Math.min(84, Math.max(35, (rightPx / rect.width) * 100));
      readerRatio = Math.round(pct * 10) / 10;
    };
    const onUp = () => {
      resizing = false;
      try {
        localStorage.setItem("mudu-reader-ratio", String(readerRatio));
      } catch {}
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  }
  let topSources = $derived(
    library.subscriptions.filter(
      (source) => !topic || (source.folder || "我的订阅") === topic,
    ),
  );
  let topFailed = $derived(library.subscriptions.filter((source) => source.lastError));
  let activeFacetCount = $derived(
    (topic ? 1 : 0) +
      (subscriptionId ? 1 : 0) +
      (Number(days) > 0 ? 1 : 0) +
      (mediaType ? 1 : 0) +
      (order !== "latest" ? 1 : 0) +
      (search.trim() ? 1 : 0),
  );
  const dayLabels = { 1: "24 小时内", 3: "3 天内", 7: "一周内", 30: "一月内" };
  const mediaLabels = { article: "文章", video: "视频", audio: "音频" };
  const orderLabels = { oldest: "最早发布", source: "按来源" };
  let commandItems = $derived.by(() => {
    const items = [
      { id: "mode:overview", group: "模式", label: "切换到总览主页", keywords: "overview home", run: () => setDisplayMode("overview") },
      { id: "mode:sidebar", group: "模式", label: "切换到侧边栏阅读", keywords: "sidebar reader", run: () => setDisplayMode("sidebar") },
      { id: "mode:ai", group: "模式", label: "切换到 AI 工作台", keywords: "ai summary rag", run: () => setDisplayMode("ai") },
      { id: "action:search", group: "操作", label: "搜索文章关键词", hint: "Ctrl+K", keywords: "search", run: () => { setDisplayMode("sidebar"); tick().then(() => openTopSearch()); } },
      { id: "action:theme", group: "操作", label: themeDark ? "切换为浅色主题" : "切换为深色主题", keywords: "深色 浅色 主题 theme dark light", run: toggleTheme },
      { id: "action:english", group: "操作", label: showEnglish ? "隐藏英文原文（仅看中文）" : "显示英文原文（双语对照）", keywords: "translate bilingual", run: toggleTopEnglish },
      { id: "action:reset", group: "操作", label: "重置全部筛选条件", keywords: "reset clear filter", run: resetTopFilters },
      { id: "action:add", group: "操作", label: "添加订阅源", keywords: "add subscription rss", run: () => openAdd() },
      { id: "action:ai-cfg", group: "操作", label: "打开 AI 模型配置", keywords: "settings model api", run: () => openSettings("ai") },
      { id: "action:settings", group: "操作", label: "打开设置与数据管理", keywords: "settings data opml", run: () => openSettings("data") },
    ];
    if (desktop) {
      items.push({ id: "action:refresh", group: "操作", label: "刷新全部订阅", keywords: "refresh sync", run: () => refresh() });
    }
    for (const view of views) {
      items.push({
        id: `view:${view.id}`,
        group: "视图",
        label: view.label,
        keywords: view.id,
        run: () => {
          setDisplayMode("sidebar");
          selectView(view.id, null, "");
        },
      });
    }
    for (const group of topicGroups) {
      items.push({
        id: `topic:${group}`,
        group: "分类",
        label: group,
        keywords: "folder topic",
        run: () => {
          setDisplayMode("sidebar");
          changeTopTopic(group);
        },
      });
    }
    for (const source of library.subscriptions) {
      items.push({
        id: `source:${source.id}`,
        group: "订阅源",
        label: source.title,
        hint: source.folder || "我的订阅",
        keywords: `${source.kind || ""} ${source.lastError ? "error 异常" : ""}`,
        run: () => {
          setDisplayMode("sidebar");
          selectView(activeView === "bilibili-rank" ? "all" : activeView, source.id, source.folder || "我的订阅");
        },
      });
    }
    return items;
  });
  let lastUpdatedAt = $derived.by(() => {
    if (activeSource) {
      return activeSource.lastSuccessfulAt || activeSource.lastFetchedAt || 0;
    }
    let latest = 0;
    for (const s of topSources) {
      const ts = s.lastSuccessfulAt || s.lastFetchedAt || 0;
      if (ts > latest) latest = ts;
    }
    return latest;
  });
  function formatUpdatedLabel(ts) {
    if (!ts) return "";
    const d = new Date(ts * 1000);
    const pad = (n) => String(n).padStart(2, "0");
    return `更新 ${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
  function formatUpdatedFull(ts) {
    if (!ts) return "尚未刷新";
    return `最近更新：${new Date(ts * 1000).toLocaleString("zh-CN")}`;
  }
  function toggleTopEnglish() {
    showEnglish = !showEnglish;
    try {
      localStorage.setItem("mudu-show-english", showEnglish ? "1" : "0");
    } catch {}
  }
  function openTopSearch() {
    topSearchOpen = true;
    tick().then(() => topSearchInput?.focus());
  }
  function resetTopFilters() {
    topic = "";
    days = 0;
    order = "latest";
    mediaType = "";
    search = "";
    feedMode = "all";
    topSearchOpen = false;
    selectView(activeView, null, "");
  }
  let heading = $derived(
    activeSource?.title ||
      views.find((view) => view.id === activeView)?.label ||
      "未读",
  );

  function notify(message) {
    toast = message;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast = "";
    }, 4500);
  }

  function toggleTheme() {
    themeDark = !themeDark;
    document.documentElement.classList.toggle("dark", themeDark);
    localStorage.setItem("mudu-theme", themeDark ? "dark" : "light");
  }

  function classicLayout() {
    localStorage.setItem("mudu-classic-ui", "1");
    location.reload();
  }

  function updateOverview(next) {
    overviewLayout = next;
    if (!saveOverview(next)) {
      notify("布局暂时无法保存，请检查本地存储空间。当前布局仍可继续使用。");
    }
  }

  function setDisplayMode(mode) {
    if (overviewLayout.mode === mode) return;
    updateOverview({ ...overviewLayout, mode });
  }

  function changeOverviewCards(cards) {
    updateOverview({ ...overviewLayout, initialized: true, cards });
  }

  function openOverviewView(card) {
    search = "";
    mediaType = card.mediaType || "";
    selectView(card.view, card.subscriptionId);
    setDisplayMode("sidebar");
  }

  function openOverviewEntry(entry, card) {
    openOverviewView(card);
    selectEntry(entry);
  }

  async function loadLibrary() {
    library = await command("get_library");
    const source = library.subscriptions.find((item) => item.id === subscriptionId);
    if (source) {
      topic = source.folder || "我的订阅";
    } else {
      subscriptionId = null;
      if (
        topic &&
        !BUILTIN_WEB_TOPICS.has(topic) &&
        !library.subscriptions.some((item) => (item.folder || "我的订阅") === topic)
      ) {
        topic = "";
      }
    }
    overviewRevision += 1;
    if (!overviewLayout.initialized) {
      changeOverviewCards([
        createCard({ view: "all" }),
        ...library.subscriptions.map((source) => createCard({ subscriptionId: source.id })),
      ]);
    }
  }

  async function loadEntries(append = false) {
    if (activeView === "bilibili-rank") return;
    if (!dataReady) return;
    const version = ++requestVersion;
    if (append) loadingMore = true;
    else loading = true;
    error = "";
    try {
      let result = await command("list_entries", {
        query: {
          view: activeView,
          subscriptionId,
          search,
          mediaType: mediaType || null,
          cursor: append ? cursor : null,
        },
      });
      if (version !== requestVersion) return;
      entries = append ? [...entries, ...result.items] : result.items;
      cursor = result.cursor;
      hasMore = result.hasMore;
      // Filters operate on the complete result, including older pages.
      const seenCursors = new Set();
      while (hasMore && cursor) {
        const key = JSON.stringify(cursor);
        if (seenCursors.has(key)) throw new Error("内容分页未能继续，请重新加载");
        seenCursors.add(key);
        result = await command("list_entries", { query: {
          view: activeView, subscriptionId, search, mediaType: mediaType || null, cursor,
        } });
        if (version !== requestVersion) return;
        entries = [...entries, ...result.items];
        cursor = result.cursor;
        hasMore = result.hasMore;
      }
    } catch (cause) {
      if (version === requestVersion) error = errorMessage(cause);
    } finally {
      if (version === requestVersion) {
        loading = false;
        loadingMore = false;
      }
    }
  }

  async function reload() {
    if (!dataReady) return;
    try {
      await loadLibrary();
      await loadEntries();
    } catch (cause) {
      error = errorMessage(cause);
    }
  }

  function selectView(view, source = null, category = "") {
    clearTimeout(searchTimer);
    requestVersion++;
    loading = false;
    loadingMore = false;
    error = "";
    activeView = view;
    subscriptionId = source;
    topic = source === null ? category
      : library.subscriptions.find((item) => item.id === source)?.folder || "我的订阅";
    entries = [];
    cursor = null;
    hasMore = false;
    selectedEntry = null;
    embedEntry = null;
    detailLoading = false;
    detailVersion++;
    if (view === "starred") {
      loadStarredArticles();
      for (const bm of webBookmarks) {
        if (!bm.imageUrl && !bm.videoUrl) {
          enrichBookmark(bm.url);
        }
      }
    }
    loadEntries();
  }

  function scheduleSearch() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => loadEntries(), 250);
  }

  async function selectEntry(entry) {
    const version = ++detailVersion;
    // Link-only sources (leaderboards, aggregators): the reader panel hosts
    // an embedded browser pointed at the original page.
    if (entry.linkOnly) {
      selectedEntry = null;
      detailLoading = false;
      entries = entries.map((item) =>
        item.id === entry.id ? { ...item, read: true } : item,
      );
      command("update_entry_state", {
        id: entry.id,
        patch: { read: true },
      })
        .then(loadLibrary)
        .catch(() => {});
      embedEntry = entry;
      return;
    }
    detailLoading = true;
    try {
      const full = await command("get_entry", { id: entry.id });
      if (version !== detailVersion) return;
      embedEntry = null;
      selectedEntry = full;
      lastProgressAt = 0;
      if (!full.read) {
        await command("update_entry_state", {
          id: full.id,
          patch: { read: true },
        });
        if (version === detailVersion)
          selectedEntry = { ...selectedEntry, read: true };
        entries = entries.map((item) =>
          item.id === full.id ? { ...item, read: true } : item,
        );
        await loadLibrary();
      }
    } catch (cause) {
      notify(errorMessage(cause));
    } finally {
      if (version === detailVersion) detailLoading = false;
    }
  }

  async function setState(field) {
    const target = selectedEntry || embedEntry;
    if (!target) return;
    const id = target.id;
    const value = !target[field];
    try {
      await command("update_entry_state", { id, patch: { [field]: value } });
      if (selectedEntry?.id === id)
        selectedEntry = { ...selectedEntry, [field]: value };
      if (embedEntry?.id === id)
        embedEntry = { ...embedEntry, [field]: value };
      entries = entries.map((entry) =>
        entry.id === id ? { ...entry, [field]: value } : entry,
      );
      if (field === "starred") {
        if (value) {
          const item = (selectedEntry?.id === id ? selectedEntry : null)
            || (embedEntry?.id === id ? embedEntry : null)
            || entries.find((e) => e.id === id);
          if (item) {
            starredArticles = [item, ...starredArticles.filter((a) => a.id !== id)];
          }
        } else {
          starredArticles = starredArticles.filter((a) => a.id !== id);
        }
      }
      await loadLibrary();
    } catch (cause) {
      notify(errorMessage(cause));
    }
  }

  async function refresh(id = null) {
    if (refreshing) return;
    refreshing = true;
    try {
      if (id) {
        await command("refresh_subscription", { id });
        notify("订阅已刷新");
      } else {
        const result = await command("refresh_all");
        notify(
          result.failed
            ? `刷新完成，${result.failed} 个来源暂时未成功`
            : "已检查所有订阅更新",
        );
      }
      await reload();
    } catch (cause) {
      notify(errorMessage(cause));
      await reload();
    } finally {
      refreshing = false;
    }
  }

  function openAdd(kind = "catalog") {
    addMode = kind === "catalog" ? "catalog" : "manual";
    addKind = kind === "catalog" ? "rss" : kind;
    addGithubMode = "releases";
    addUrl = kind === "hackernews" ? "top" : kind === "newsnow" ? "zhihu" : "";
    addTitle = "";
    addFolder = "";
    formError = "";
    linkOnly = kind === "hackernews" || kind === "newsnow";
    allowPrivateNetwork = false;
    modal = "add";
  }

  async function toggleLinkOnly() {
    if (!activeSource) return;
    const next = !activeSource.linkOnly;
    try {
      await command("set_subscription_link_only", {
        id: activeSource.id,
        linkOnly: next,
      });
      library = {
        ...library,
        subscriptions: library.subscriptions.map((source) =>
          source.id === activeSource.id ? { ...source, linkOnly: next } : source,
        ),
      };
      await loadEntries();
      notify(next ? "已切换：点开条目直接打开原网页" : "已切换：站内阅读");
    } catch (cause) {
      notify(errorMessage(cause));
    }
  }

  async function addSubscription(event) {
    event.preventDefault();
    busy = true;
    formError = "";
    try {
      const source = await command("add_subscription", {
        input: {
          url: addKind === "github" && addGithubMode === "search"
            ? `search:${addUrl.trim()}`
            : addUrl.trim(),
          kind: addKind,
          title: addTitle.trim() || null,
          folder: addFolder.trim(),
          rsshubUrl: ["rsshub", "bilibili"].includes(addKind) ? rsshubUrl.trim() : null,
          apiBaseUrl: addKind === "newsnow" ? newsnowUrl.trim() : null,
          allowPrivateNetwork,
          linkOnly,
        },
      });
      if (["rsshub", "bilibili"].includes(addKind)) {
        localStorage.setItem("mudu-rsshub-url", rsshubUrl.trim());
      }
      if (addKind === "newsnow") localStorage.setItem("mudu-newsnow-url", newsnowUrl.trim());
      modal = "";
      await loadLibrary();
      if (overviewLayout.mode === "overview" &&
          !overviewLayout.cards.some((card) => card.subscriptionId === source.id)) {
        changeOverviewCards([...overviewLayout.cards, createCard({ subscriptionId: source.id })]);
      }
      selectView("all", source.id);
      notify("订阅已添加，正在获取最新内容");
      await refresh(source.id);
    } catch (cause) {
      formError = errorMessage(cause);
    } finally {
      busy = false;
    }
  }

  async function removeSource() {
    if (!pendingDelete) return;
    busy = true;
    try {
      await command("delete_subscription", { id: pendingDelete.id });
      pendingDelete = null;
      modal = "";
      selectView("all");
      await reload();
      notify("订阅已移除");
    } catch (cause) {
      notify(errorMessage(cause));
    } finally {
      busy = false;
    }
  }

  async function external(target) {
    const url = typeof target === "string" ? target : target?.url;
    if (!url) return;
    try {
      await command("open_external", { url });
    } catch (cause) {
      notify(errorMessage(cause));
    }
  }

  async function openBilibili() {
    try {
      await command("open_bilibili_player", {
        bvid: selectedEntry.bvid,
        page: 1,
      });
    } catch (cause) {
      notify(errorMessage(cause));
    }
  }

  async function saveProgress(event, force = false) {
    const media = event.currentTarget;
    const id = Number(media.dataset.entryId);
    if (!Number.isFinite(media.duration) || !id) return;
    const now = Date.now();
    if (!force && now - lastProgressAt < 5000) return;
    lastProgressAt = now;
    try {
      await command("save_progress", {
        id,
        position: media.currentTime,
        duration: media.duration,
      });
    } catch (cause) {
      if (force) notify(errorMessage(cause));
    }
  }

  function restoreProgress(event) {
    const media = event.currentTarget;
    if (
      selectedEntry?.position > 0 &&
      selectedEntry.position < media.duration - 3
    ) {
      media.currentTime = selectedEntry.position;
    }
  }

  async function importOpml(event) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    if (!file) return;
    busy = true;
    try {
      const result = await command("import_opml", {
        content: await file.text(),
      });
      await reload();
      notify(
        `已导入 ${result.imported} 个订阅${result.skipped ? `，跳过 ${result.skipped} 个重复项` : ""}${result.errors.length ? `，${result.errors.length} 项未成功` : ""}`,
      );
    } catch (cause) {
      notify(errorMessage(cause));
    } finally {
      busy = false;
      input.value = "";
    }
  }

  async function exportOpml() {
    try {
      const content = await command("export_opml");
      const url = URL.createObjectURL(
        new Blob([content], { type: "text/x-opml;charset=utf-8" }),
      );
      const link = document.createElement("a");
      link.href = url;
      link.download = "订阅列表.opml";
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      notify("已导出订阅列表");
    } catch (cause) {
      notify(errorMessage(cause));
    }
  }

  async function backup() {
    busy = true;
    try {
      const result = await command("backup_library");
      notify(`备份已保存到 ${result.path}`);
    } catch (cause) {
      notify(errorMessage(cause));
    } finally {
      busy = false;
    }
  }

  async function cleanupDb() {
    busy = true;
    try {
      const result = await command("cleanup_database");
      const mb = (bytes) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;
      notify(
        `清理完成：${mb(result.beforeBytes)} → ${mb(result.afterBytes)}` +
          (result.orphanStatesRemoved ? `（清理 ${result.orphanStatesRemoved} 条孤立记录）` : ""),
      );
    } catch (cause) {
      notify(errorMessage(cause));
    } finally {
      busy = false;
    }
  }

  async function openSettings(tab = "ai") {
    settingsTab = tab;
    modal = "settings";
    try {
      appInfo = await command("get_app_info");
    } catch (cause) {
      if (desktop) notify(errorMessage(cause));
    }
  }

  function handleWindowPointerDown(event) {
    if (topOptionsOpen && topControlsEl && event.target instanceof Node && !topControlsEl.contains(event.target)) {
      topOptionsOpen = false;
    }
  }

  function keyboard(event) {
    if (event.key === "Escape") {
      if (commandPaletteOpen) {
        commandPaletteOpen = false;
        return;
      }
      if (topOptionsOpen) {
        topOptionsOpen = false;
        return;
      }
      if (!busy) modal = "";
      return;
    }
    if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === "p") {
      event.preventDefault();
      commandPaletteOpen = !commandPaletteOpen;
      return;
    }
    if (modal || commandPaletteOpen) return;
    if (
      event.target instanceof HTMLElement &&
      ["INPUT", "TEXTAREA", "SELECT"].includes(event.target.tagName)
    )
      return;
    if ((event.ctrlKey || event.metaKey) && event.key === "k") {
      event.preventDefault();
      setDisplayMode("sidebar");
      tick().then(() => openTopSearch());
      return;
    }
    if (overviewLayout.mode === "sidebar" && !event.ctrlKey && !event.metaKey && !event.altKey &&
        (event.key === "j" || event.key === "k")) {
      // Link-only entries open a browser window, so keyboard navigation
      // skips them instead of spamming tabs.
      const step = event.key === "j" ? 1 : -1;
      let index =
        entries.findIndex((entry) => entry.id === selectedEntry?.id) + step;
      while (entries[index]?.linkOnly) index += step;
      if (entries[index]) selectEntry(entries[index]);
    }
  }

  async function syncSettingsWithDb() {
    if (!desktop || isAiFloating) return;
    const keys = [
      "mudu-ai-store-v1",
      "mudu-ai-config-v1",
      "mudu-auto-briefing-v1",
      "mudu-overview-v1",
      "mudu-show-english",
      "mudu-theme",
      "mudu-rsshub-url",
      "mudu-newsnow-url",
      "mudu-github-summary-v2",
      "mudu-web-bookmarks-v1",
    ];
    try {
      const saved = (await command("get_app_settings")) || {};
      let restoredAi = false;
      let restoredOverview = false;
      let restoredBookmarks = false;
      for (const key of keys) {
        const dbVal = typeof saved[key] === "string" ? saved[key] : "";
        const localVal = localStorage.getItem(key);
        if (key === "mudu-ai-store-v1") {
          const dbReal = Boolean(dbVal) && !isPlaceholderAiStore(dbVal);
          const localReal = Boolean(localVal) && !isPlaceholderAiStore(localVal);
          if (dbReal) {
            if (localVal !== dbVal) {
              localStorage.setItem(key, dbVal);
            }
            lastSyncedAiStore = dbVal;
            restoredAi = true;
          } else if (localReal) {
            lastSyncedAiStore = localVal;
            if (localVal !== dbVal) {
              command("set_app_setting", { key, value: localVal }).catch(() => {});
            }
          } else if (typeof saved["mudu-ai-config-v1"] === "string" && saved["mudu-ai-config-v1"]) {
            // Fall back to legacy single-provider config stored in SQLite.
            localStorage.removeItem(key);
            localStorage.setItem("mudu-ai-config-v1", saved["mudu-ai-config-v1"]);
            restoredAi = true;
          }
          continue;
        }
        if (dbVal && !localVal) {
          localStorage.setItem(key, dbVal);
          if (key === "mudu-ai-config-v1") restoredAi = true;
          if (key === "mudu-overview-v1") restoredOverview = true;
          if (key === "mudu-web-bookmarks-v1") restoredBookmarks = true;
          if (key === "mudu-theme") {
            const dark = dbVal !== "light";
            themeDark = dark;
            document.documentElement.classList.toggle("dark", dark);
          }
          if (key === "mudu-rsshub-url") rsshubUrl = dbVal;
          if (key === "mudu-newsnow-url") newsnowUrl = dbVal;
        } else if (localVal && localVal !== dbVal) {
          command("set_app_setting", { key, value: localVal }).catch(() => {});
        }
      }
      if (restoredAi) {
        aiStore = loadAiStore();
        lastSyncedAiStore = JSON.stringify(aiStore);
      }
      if (restoredOverview) overviewLayout = loadOverview();
      if (restoredBookmarks) webBookmarks = loadBookmarks();
    } catch {}
    dbSettingsLoaded = true;
  }

  onMount(() => {
    let unlisten;
    let disposed = false;
    syncSettingsWithDb();
    reload();
    subscribeToLibrary(() => reload())
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch((cause) => {
        error = errorMessage(cause);
      });
    return () => {
      disposed = true;
      unlisten?.();
      clearTimeout(searchTimer);
      clearTimeout(toastTimer);
    };
  });
  $effect(() => {
    if (isAiFloating) {
      document.documentElement.classList.add("ai-floating-root");
      document.documentElement.style.cssText =
        "min-width:0!important;width:100%!important;height:100%!important;margin:0!important;overflow:hidden!important;";
      document.body.style.cssText =
        "min-width:0!important;width:100%!important;height:100%!important;margin:0!important;overflow:hidden!important;";
      const onStorage = (event) => {
        if (event.key === "mudu-ai-floating-ctx") {
          floatingCtx = readFloatingContext();
        } else if (event.key === "mudu-ai-config-v1") {
          aiStore = loadAiStore();
        }
      };
      window.addEventListener("storage", onStorage);
      return () => window.removeEventListener("storage", onStorage);
    }
    const activeBrowserLabel =
      overviewLayout.mode === "sidebar" && activeView !== "bilibili-rank" && activeView !== "starred" && topic === "LINUX DO"
        ? "linuxdo-embed"
        : overviewLayout.mode === "sidebar" && activeView !== "bilibili-rank" && activeView !== "starred" && topic === "HF Papers"
          ? "hf-papers-embed"
          : overviewLayout.mode === "sidebar" && embedEntry
            ? "site-embed"
            : null;
    const slimEntry = selectedEntry
      ? { id: selectedEntry.id, title: selectedEntry.title, url: selectedEntry.url }
      : null;
    try {
      localStorage.setItem(
        "mudu-ai-floating-ctx",
        JSON.stringify({ activeBrowserLabel, selectedEntry: slimEntry }),
      );
    } catch {}
  });
</script>

<svelte:window
  onkeydown={(e) => { if (!isAiFloating) keyboard(e); }}
  onpointerdown={(e) => { if (!isAiFloating) handleWindowPointerDown(e); }}
/>

{#if isAiFloating}
  <AiDockPanel
    {desktop}
    floating={true}
    bind:aiStore
    activeBrowserLabel={floatingCtx.activeBrowserLabel || null}
    selectedEntry={floatingCtx.selectedEntry || null}
    onclose={() => desktop && command("toggle_ai_floating")}
  />
{:else}
<div class="workspace">
  <header class="workspace-header">
    <div class="workspace-brand-group">
      {#if overviewLayout.mode === "sidebar"}
        <button
          class="workspace-icon sidebar-toggle"
          class:active={sidebarOpen}
          aria-pressed={sidebarOpen}
          title={sidebarOpen ? "收起侧边栏" : "展开侧边栏"}
          aria-label={sidebarOpen ? "收起侧边栏" : "展开侧边栏"}
          onclick={() => (sidebarOpen = !sidebarOpen)}
        >
          <PanelLeft size={16} />
        </button>
      {/if}
      <button class="workspace-brand" onclick={() => setDisplayMode("overview")} title="返回总览主页">
        <BookOpen size={18} strokeWidth={1.6} /><span>订阅阅读</span>
      </button>
    </div>
    <nav class="display-modes" aria-label="显示模式">
      <button class:active={overviewLayout.mode === "overview"}
        aria-pressed={overviewLayout.mode === "overview"}
        onclick={() => setDisplayMode("overview")}>
        <LayoutGrid size={14} /><span>总览</span>
      </button>
      <button class:active={overviewLayout.mode === "sidebar"}
        aria-pressed={overviewLayout.mode === "sidebar"}
        onclick={() => setDisplayMode("sidebar")}>
        <PanelLeft size={14} /><span>侧边栏</span>
      </button>
      <button class:active={overviewLayout.mode === "ai"}
        aria-pressed={overviewLayout.mode === "ai"}
        onclick={() => setDisplayMode("ai")}>
        <Sparkles size={14} /><span>AI</span>
      </button>
      <button class:active={overviewLayout.mode === "automation"}
        aria-pressed={overviewLayout.mode === "automation"}
        onclick={() => setDisplayMode("automation")}>
        <Workflow size={14} /><span>自动化</span>
      </button>
    </nav>
    <div class="workspace-actions">
      {#if overviewLayout.mode === "sidebar"}
        <button
          class="workspace-icon"
          class:active={aiDockOpen}
          aria-pressed={aiDockOpen}
          title="弹出/收起 AI 悬浮卡片"
          aria-label="弹出或收起 AI 悬浮卡片"
          onclick={async () => {
            if (!desktop) return;
            try {
              aiDockOpen = await command("toggle_ai_floating");
            } catch (cause) {
              notify(errorMessage(cause));
            }
          }}
        >
          <Sparkles size={16} />
        </button>
      {/if}
      <button class="workspace-icon" title="命令面板 · Ctrl+Shift+P" aria-label="命令面板" onclick={() => (commandPaletteOpen = true)}><Command size={15} /></button>
      <button class="workspace-icon classic-switch" title="切回原界面" onclick={classicLayout}>原界面</button>
      <button class="workspace-icon" title={themeDark ? "切换为浅色主题" : "切换为深色主题"}
        onclick={toggleTheme}>
        {#if themeDark}<Sun size={16} />{:else}<Moon size={16} />{/if}
      </button>
      <button class="workspace-icon" title="AI 模型配置" aria-label="AI 模型配置" onclick={() => openSettings("ai")}><SlidersHorizontal size={16} /></button>
      <button class="workspace-icon" title="设置与数据" aria-label="设置与数据" onclick={() => openSettings("data")}><Settings2 size={16} /></button>
    </div>
  </header>

  <div class="workspace-stage">
    <div
      class="stage-layer overview-layer"
      class:is-active={overviewLayout.mode === "overview"}
      inert={overviewLayout.mode !== "overview"}
    >
      {#if error}
        <div class="overview-load-error" role="alert">
          <span>{error}</span><button onclick={reload}>重试</button>
        </div>
      {/if}
      <Overview
        {library}
        cards={overviewLayout.cards}
        {desktop}
        {refreshing}
        revision={overviewRevision}
        oncardschange={changeOverviewCards}
        onopen={openOverviewEntry}
        onopenview={openOverviewView}
        onaddsubscription={() => openAdd()}
        onrefresh={() => refresh()}
        onnotify={notify}
      />
    </div>

    <div
      bind:this={appShellEl}
      class="app-shell stage-layer sidebar-layer"
      class:is-active={overviewLayout.mode === "sidebar"}
      class:sidebar-collapsed={!sidebarOpen}
      class:is-resizing={resizing}
      style:--custom-reader-w={`${readerRatio}%`}
      inert={overviewLayout.mode === "overview"}
      class:has-reader={selectedEntry !== null || embedEntry !== null}
    >
      <Sidebar
        {views}
        {activeView}
        {subscriptionId}
        {library}
        {refreshing}
        {desktop}
        onselect={selectView}
        onadd={() => openAdd()}
        onrefresh={() => refresh()}
        onsettings={openSettings}
      />
      {#if activeView !== "bilibili-rank" && activeView !== "starred"}
        <div class="top-workspace-bars">
          <nav class="topic-tabs top-topic-bar" aria-label="资讯分类">
            <button class:active={!topic} aria-pressed={!topic} onclick={() => changeTopTopic("")}>全部</button>
            {#each topicGroups as group (group)}
              <button class:active={topic === group} aria-pressed={topic === group} title={group} onclick={() => changeTopTopic(group)}>{group}</button>
            {/each}
            <button class:active={topic === "LINUX DO"} aria-pressed={topic === "LINUX DO"} title="打开 LINUX DO 网页" onclick={() => changeTopTopic("LINUX DO")}>LINUX DO</button>
            <button class:active={topic === "HF Papers"} aria-pressed={topic === "HF Papers"} title="打开 Hugging Face Papers" onclick={() => changeTopTopic("HF Papers")}>HF Papers</button>
          </nav>
          <div class="top-compact-controls" bind:this={topControlsEl}>
            <section class="top-compact-toolbar" aria-label="信息筛选">
              <select class="top-pill-select top-source-select" aria-label="信息来源" value={subscriptionId || ""} onchange={(event) => selectView(activeView, event.currentTarget.value ? Number(event.currentTarget.value) : null, topic)}>
                <option value="">信源 / 话题</option>
                {#each topSources as source}<option value={source.id}>{source.lastError ? "⚠ " : ""}{source.title}</option>{/each}
              </select>
              <div class="top-toolbar-tools">
                <div class="top-compact-search" class:open={topSearchOpen || Boolean(search)}>
                  <button class="action-icon" title="搜索 · Ctrl K" aria-label="展开搜索" onclick={openTopSearch}><Search size={16} /></button>
                  <input id="search" bind:this={topSearchInput} aria-label="搜索内容" placeholder="搜索关键词" bind:value={search} tabindex={topSearchOpen ? 0 : -1} onfocus={() => (topSearchOpen = true)} onblur={() => { if (!search) topSearchOpen = false; }} oninput={scheduleSearch} onkeydown={(event) => { if (event.key === "Escape") { search = ""; topSearchOpen = false; loadEntries(); event.currentTarget.blur(); event.stopPropagation(); } }} />
                </div>
                <button class="action-icon" class:active={topOptionsOpen || Number(days) > 0 || Boolean(mediaType) || order !== "latest"} title="更多筛选与排序" aria-label="更多筛选与排序" aria-expanded={topOptionsOpen} onclick={() => (topOptionsOpen = !topOptionsOpen)}><SlidersHorizontal size={16} /></button>
                <button class="action-icon" class:active={!showEnglish} title={showEnglish ? "隐藏英文原文（仅看中文）" : "显示英文原文（双语对照）"} aria-label={showEnglish ? "隐藏英文原文" : "显示英文原文"} aria-pressed={!showEnglish} onclick={toggleTopEnglish}><Languages size={15} /></button>
                <button class="action-icon" title={columns === "list" ? "切换为双列" : "切换为列表"} aria-label={columns === "list" ? "双列排列" : "列表排列"} onclick={() => (columns = columns === "list" ? "grid" : "list")}>{#if columns === "list"}<Grid2X2 size={15} />{:else}<Rows3 size={15} />{/if}</button>
                <button class="action-icon" title={refreshing ? "正在检查更新" : "检查更新"} aria-label="检查更新" disabled={!desktop || refreshing} onclick={() => refresh(subscriptionId)}><RefreshCw size={16} class={refreshing ? "spin" : ""} /></button>
                <button class="action-icon" title="重置筛选" aria-label="重置筛选" onclick={resetTopFilters}><RotateCcw size={15} /></button>
                {#if refreshing}
                  <span class="top-updated-at">正在更新…</span>
                {:else if lastUpdatedAt}
                  <span class="top-updated-at" title={formatUpdatedFull(lastUpdatedAt)}>{formatUpdatedLabel(lastUpdatedAt)}</span>
                {/if}
              </div>
            </section>
            {#if topOptionsOpen}
              <section class="top-filter-popover" aria-label="更多筛选">
                <label>发布时间<select aria-label="发布时间" bind:value={days}><option value={0}>不限时间</option><option value={1}>最近 24 小时</option><option value={3}>最近 3 天</option><option value={7}>最近一周</option><option value={30}>最近一个月</option></select></label>
                <label>内容类型<select aria-label="内容类型" bind:value={mediaType} onchange={() => loadEntries()}><option value="">全部类型</option><option value="article">文章</option><option value="video">视频</option><option value="audio">音频</option></select></label>
                <label>排序方式<select aria-label="排序方式" bind:value={order}><option value="latest">最新发布</option><option value="oldest">最早发布</option><option value="source">按来源排列</option></select></label>
                <div class="top-filter-status">{entries.length} 条已加载 · {library.subscriptions.length} 个来源</div>
                {#if activeSource}
                  <div class="top-source-tools">
                    <span>{activeSource.title}</span>
                    <button class="action-icon" title="切换阅读方式" aria-label="切换阅读方式" onclick={toggleLinkOnly}><ExternalLink size={15} /></button>
                    <button class="action-icon" title="移除此订阅" aria-label="移除此订阅" onclick={() => { pendingDelete = activeSource; modal = "delete"; }}><Trash2 size={15} /></button>
                  </div>
                {/if}
                {#if topFailed.length}
                  <div class="top-filter-failures">
                    <span>{topFailed.length} 个来源更新异常</span>
                    {#each topFailed as source}
                      <button title={source.lastError} onclick={() => { topic = ""; selectView(activeView, source.id, ""); topOptionsOpen = false; }}>{source.title}<ArrowUpRight size={12} /></button>
                    {/each}
                  </div>
                {/if}
              </section>
            {/if}
          </div>
        </div>
      {/if}
      <div class="view-stage">
        {#key activeView}
          <div class="view-pane">
            {#if activeView === "bilibili-rank"}
              <BilibiliRank {desktop} onnotify={notify} />
            {:else if activeView === "starred"}
              <StarredPage
                bookmarks={webBookmarks}
                {starredArticles}
                selectedEntryId={selectedEntry?.id ?? null}
                selectedUrl={embedEntry?.url ?? ""}
                onopenbookmark={openBookmarkedPage}
                onopenarticle={selectEntry}
                onaddbookmark={handleAddBookmark}
                onremovebookmark={handleRemoveBookmark}
                onunstararticle={handleUnstarArticle}
              />
            {:else if topic === "LINUX DO"}
              <LinuxdoWeb
                overlayOpen={modal !== "" || overviewLayout.mode !== "sidebar"}
                onbookmark={handleToggleBookmark}
                onnotify={notify}
              />
            {:else if topic === "HF Papers"}
              <EmbeddedSiteWeb
                siteId="hf-papers"
                homeUrl={hfPapersHomeUrl}
                title="Hugging Face Papers"
                overlayOpen={modal !== "" || overviewLayout.mode !== "sidebar"}
                bookmarks={webBookmarks}
                onbookmarktoggle={handleToggleBookmark}
                onnotify={notify}
              />
            {:else}
              {#if topFailed.length && !failureBannerDismissed}
                <div class="top-failure-banner" role="status" aria-live="polite">
                  <AlertTriangle size={14} />
                  <span class="failure-summary">{topFailed.length} 个订阅源更新异常</span>
                  <div class="failure-pills">
                    {#each topFailed.slice(0, 3) as source (source.id)}
                      <button
                        class="failure-pill"
                        title={source.lastError}
                        onclick={() => {
                          topic = "";
                          selectView(activeView, source.id, "");
                        }}
                      >
                        {source.title}
                      </button>
                    {/each}
                    {#if topFailed.length > 3}
                      <button class="failure-pill" onclick={() => (topOptionsOpen = true)}>
                        +{topFailed.length - 3} 更多
                      </button>
                    {/if}
                  </div>
                  <div class="failure-actions">
                    {#if desktop}
                      <button class="failure-retry" disabled={refreshing} onclick={() => refresh()}>重试</button>
                    {/if}
                    <button class="failure-dismiss" aria-label="暂时收起异常提示" title="暂时收起" onclick={() => (failureBannerDismissed = true)}>
                      <X size={13} />
                    </button>
                  </div>
                </div>
              {/if}
              {#if activeFacetCount > 0}
                <div class="active-facets-bar" aria-label="当前已选筛选条件">
                  <span class="facets-label">筛选</span>
                  {#if topic}
                    <button class="facet-chip" onclick={() => changeTopTopic("")}>
                      <span>分类：{topic}</span><X size={12} />
                    </button>
                  {/if}
                  {#if activeSource}
                    <button class="facet-chip" onclick={() => selectView(activeView, null, topic)}>
                      <span>信源：{activeSource.title}</span><X size={12} />
                    </button>
                  {/if}
                  {#if Number(days) > 0}
                    <button class="facet-chip" onclick={() => { days = 0; loadEntries(); }}>
                      <span>时间：{dayLabels[Number(days)] || `${days} 天内`}</span><X size={12} />
                    </button>
                  {/if}
                  {#if mediaType}
                    <button class="facet-chip" onclick={() => { mediaType = ""; loadEntries(); }}>
                      <span>类型：{mediaLabels[mediaType] || mediaType}</span><X size={12} />
                    </button>
                  {/if}
                  {#if order !== "latest"}
                    <button class="facet-chip" onclick={() => { order = "latest"; loadEntries(); }}>
                      <span>排序：{orderLabels[order] || order}</span><X size={12} />
                    </button>
                  {/if}
                  {#if search.trim()}
                    <button class="facet-chip" onclick={() => { search = ""; topSearchOpen = false; loadEntries(); }}>
                      <span>关键词：{search.trim()}</span><X size={12} />
                    </button>
                  {/if}
                  <button class="facet-clear-all" onclick={resetTopFilters}>清空全部</button>
                </div>
              {/if}
              <EntryList
                {heading}
                {entries}
                selectedId={embedEntry?.id ?? selectedEntry?.id ?? null}
                {loading}
                {loadingMore}
                {hasMore}
                {error}
                {desktop}
                {refreshing}
                {activeSource}
                {library}
                bind:topic
                onsource={(id) => selectView(activeView, id, topic)}
                hasSubscriptions={library.subscriptions.length > 0}
                showTopicTabs={false}
                showCompactControls={false}
                bind:feedMode
                bind:days
                bind:order
                bind:columns
                bind:showEnglish
                bind:search
                bind:mediaType
                onsearch={scheduleSearch}
                onmedia={loadEntries}
                onselect={selectEntry}
                onread={selectEntry}
                onexternal={external}
                onrefresh={() => refresh(subscriptionId)}
                ondelete={(source) => {
                  pendingDelete = source;
                  modal = "delete";
                }}
                ontogglelink={toggleLinkOnly}
                onloadmore={() => loadEntries(true)}
                onretry={reload}
                onadd={() => openAdd()}
              />
            {/if}
          </div>
        {/key}
      </div>
      <div
        class="pane-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label="拖动调节左右栏宽度"
        onpointerdown={startResize}
      ></div>
      <div
        class="reader-backdrop"
        aria-hidden="true"
        onclick={() => {
          selectedEntry = null;
          embedEntry = null;
          detailVersion++;
        }}
      ></div>
      <Reader
        entry={selectedEntry}
        embedEntry={embedEntry
          ? {
              ...embedEntry,
              starred: embedEntry.isBookmark
                ? isBookmarked(webBookmarks, embedEntry.url)
                : embedEntry.starred,
            }
          : null}
        overlayOpen={modal !== "" || overviewLayout.mode !== "sidebar"}
        onembedclose={() => (embedEntry = null)}
        onstate={(field) => {
          if (field === "starred" && embedEntry?.isBookmark) {
            handleToggleBookmark({ title: embedEntry.title, url: embedEntry.url });
            return;
          }
          setState(field);
        }}
        {detailLoading}
        {desktop}
        {busy}
        onexternal={external}
        onbilibili={openBilibili}
        onprogress={saveProgress}
        onrestore={restoreProgress}
        onnotify={notify}
        onadd={openAdd}
        onimport={() => importInput?.click()}
        onback={() => {
          selectedEntry = null;
          detailVersion++;
        }}
      />
    </div>

    <div
      class="stage-layer ai-layer"
      class:is-active={overviewLayout.mode === "ai"}
      inert={overviewLayout.mode !== "ai"}
    >
      <AiSummary
        {desktop}
        active={overviewLayout.mode === "ai"}
        {topicGroups}
        bookmarks={webBookmarks}
        bind:aiStore
        onbookmarktoggle={handleToggleBookmark}
        onopenconfig={() => openSettings("ai")}
        onnotify={notify}
      />
    </div>

    <div
      class="stage-layer automation-layer"
      class:is-active={overviewLayout.mode === "automation"}
      inert={overviewLayout.mode !== "automation"}
    >
      <AutomationPage
        {desktop}
        active={overviewLayout.mode === "automation"}
        bind:aiStore
        onopenconfig={() => openSettings("ai")}
        onnotify={notify}
        onopenurl={(url) => (desktop ? command("open_external", { url }).catch(() => window.open(url, "_blank", "noopener")) : window.open(url, "_blank", "noopener"))}
      />
    </div>
  </div>
</div>

<input
  type="file"
  accept=".opml,.xml,text/xml,application/xml"
  bind:this={importInput}
  onchange={importOpml}
  class="hidden-input"
  aria-label="导入 OPML 文件"
/>

<AddSubscriptionDialog
  open={modal === "add"}
  {busy}
  {desktop}
  bind:error={formError}
  bind:mode={addMode}
  bind:kind={addKind}
  bind:githubMode={addGithubMode}
  bind:url={addUrl}
  bind:title={addTitle}
  bind:folder={addFolder}
  bind:rsshubUrl={rsshubUrl}
  bind:newsnowUrl={newsnowUrl}
  bind:allowPrivateNetwork={allowPrivateNetwork}
  bind:linkOnly={linkOnly}
  onclose={() => (modal = "")}
  onsubmit={addSubscription}
/>
<DeleteDialog
  open={modal === "delete"}
  {busy}
  source={pendingDelete}
  onclose={() => (modal = "")}
  onconfirm={removeSource}
/>
<SettingsDialog
  open={modal === "settings"}
  {busy}
  {desktop}
  {appInfo}
  {themeDark}
  ontoggletheme={toggleTheme}
  bind:aiStore
  initialTab={settingsTab}
  onclose={() => (modal = "")}
  onimport={() => importInput?.click()}
  onexport={exportOpml}
  onbackup={backup}
  oncleanup={cleanupDb}
/>
<CommandPalette bind:open={commandPaletteOpen} items={commandItems} />
<Toast message={toast} ondismiss={() => (toast = "")} />
{/if}
