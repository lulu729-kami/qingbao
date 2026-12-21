<script module>
  // Keep a large overview from issuing a request for every card at once.
  let activeRequests = 0;
  const pendingRequests = [];
  function scheduleRequest(task) {
    return new Promise((resolve, reject) => {
      pendingRequests.push({ task, resolve, reject });
      drainRequests();
    });
  }
  function drainRequests() {
    while (activeRequests < 4 && pendingRequests.length) {
      const request = pendingRequests.shift();
      activeRequests++;
      Promise.resolve().then(request.task).then(request.resolve, request.reject).finally(() => {
        activeRequests--;
        drainRequests();
      });
    }
  }
</script>

<script>
  import {
    AlertCircle, ArrowUpRight, BookOpen, Clock3, ExternalLink, Flame,
    Github, GripVertical, Headphones, Inbox, LoaderCircle, Newspaper,
    RefreshCw, Rss, Star, Video, X,
  } from "lucide-svelte";
  import { command, dataReady, errorMessage } from "../api.js";
  import { formatTime } from "../format.js";
  import BilingualTitle from "./BilingualTitle.svelte";

  let {
    card,
    source = null,
    desktop = false,
    revision = 0,
    dragging = false,
    onremove,
    onopen,
    onopenview,
    ondragstart,
    onmovekey,
  } = $props();

  const viewNames = { all: "全部消息", unread: "未读消息", starred: "我的收藏", later: "稍后阅读" };
  const mediaNames = { article: "文章", video: "视频", audio: "音频" };
  let host = $state(null);
  let visible = $state(false);
  let items = $state([]);
  let loading = $state(false);
  let error = $state("");
  let retry = $state(0);
  let version = 0;
  const missing = $derived(card.type === "subscription" && !source);
  const title = $derived(source?.title || (missing ? "订阅已移除" : viewNames[card.view] || "全部消息"));
  const subtitle = $derived(
    card.mediaType
      ? mediaNames[card.mediaType]
      : source
        ? ({ github: "GitHub", hackernews: "Hacker News", newsnow: "热点消息", bilibili: "哔哩哔哩", rsshub: "RSSHub", rss: "RSS 订阅" }[source.kind] || "订阅消息")
        : "聚合视图",
  );
  const Icon = $derived(
    source
      ? ({ github: Github, hackernews: Newspaper, newsnow: Flame, bilibili: Video }[source.kind] || Rss)
      : ({ all: BookOpen, unread: Inbox, starred: Star, later: Clock3 }[card.view] || BookOpen),
  );

  $effect(() => {
    if (!host) return;
    if (typeof IntersectionObserver === "undefined") {
      visible = true;
      return;
    }
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      visible = true;
      observer.disconnect();
    }, { rootMargin: "300px" });
    observer.observe(host);
    return () => observer.disconnect();
  });

  $effect(() => {
    const ready = visible && dataReady && !missing;
    const query = {
      view: card.view,
      subscriptionId: card.type === "subscription" ? card.subscriptionId : null,
      search: "",
      mediaType: card.mediaType || null,
      cursor: null,
    };
    revision;
    retry;
    const current = ++version;
    let disposed = false;
    if (!ready) {
      items = [];
      loading = false;
      error = "";
      return;
    }
    loading = true;
    error = "";
    scheduleRequest(async () => {
      if (disposed) return null;
      return command("list_entries", { query });
    }).then((result) => {
      if (disposed || current !== version || !result) return;
      items = result.items.slice(0, 12);
    }).catch((cause) => {
      if (!disposed && current === version) error = errorMessage(cause);
    }).finally(() => {
      if (!disposed && current === version) loading = false;
    });
    return () => { disposed = true; };
  });
</script>

<article class="overview-card" class:dragging bind:this={host} aria-label={title}>
  <header class="card-header">
    <button
      class="drag-handle"
      aria-label={`移动卡片：${title}`}
      title="拖动调整位置，或使用方向键移动"
      onpointerdown={ondragstart}
      onkeydown={onmovekey}
    ><GripVertical size={16} /></button>
    <span class="source-icon"><Icon size={16} /></span>
    <div class="card-heading">
      <h2 title={title}>{title}</h2>
      <span>{subtitle}</span>
    </div>
    {#if source?.unreadCount}<span class="unread-count" title="未读消息">{source.unreadCount}</span>{/if}
    <div class="card-actions">
      <button class="icon-button" title="重新读取消息" aria-label={`重新读取：${title}`} disabled={loading || !dataReady || missing} onclick={() => (retry += 1)}>
        <RefreshCw size={13} class={loading ? "spin" : ""} />
      </button>
      <button class="icon-button" title="移除卡片" aria-label={`移除卡片：${title}`} onclick={() => onremove?.()}><X size={14} /></button>
    </div>
  </header>

  <div class="card-content" aria-busy={loading}>
    {#if missing}
      <div class="card-state"><AlertCircle size={22} /><strong>这个订阅已被移除</strong><p>可以移除卡片，或添加新的订阅。</p></div>
    {:else if !dataReady}
      <div class="card-state"><Rss size={22} /><strong>在桌面应用中查看消息</strong><p>卡片布局已保存，订阅内容将在应用中加载。</p></div>
    {:else if error}
      <div class="card-state"><AlertCircle size={22} /><strong>消息暂时无法读取</strong><p>{error}</p><button class="retry" onclick={() => (retry += 1)}>重试</button></div>
    {:else if loading && !items.length}
      <div class="skeleton" aria-label="正在读取消息">{#each [0, 1, 2, 3, 4] as row (row)}<div><span></span><small></small></div>{/each}</div>
    {:else if items.length}
      <div class="message-list">
        {#each items as entry, index (entry.id)}
          <button class="message" class:read={entry.read} onclick={() => onopen?.(entry)}>
            <span class="message-number" class:unread={!entry.read}>{String(index + 1).padStart(2, "0")}</span>
            <span class="message-body">
              <strong><BilingualTitle text={entry.title} {desktop} /></strong>
              <span class="message-meta">
                {#if card.type !== "subscription"}<span class="message-source">{entry.sourceTitle}</span>{/if}
                {#if formatTime(entry.publishedAt)}<time>{formatTime(entry.publishedAt)}</time>{/if}
                {#if entry.kind === "video"}<Video size={11} />{:else if entry.kind === "audio"}<Headphones size={11} />{:else if entry.linkOnly}<ExternalLink size={10} />{/if}
                {#if entry.starred}<Star size={10} />{/if}
              </span>
            </span>
            <ArrowUpRight class="open-arrow" size={13} />
          </button>
        {/each}
      </div>
    {:else if visible}
      <div class="card-state"><Inbox size={22} /><strong>{card.view === "unread" ? "暂时没有未读消息" : "这里还没有消息"}</strong><p>{source?.lastError || "刷新订阅后，新内容会出现在这里。"}</p></div>
    {/if}
  </div>

  <footer class="card-footer">
    <span>{missing ? "可重新添加来源" : loading ? "正在读取消息" : items.length ? `最近 ${items.length} 条消息` : "关注的消息，留在这里"}</span>
    <button disabled={missing} onclick={() => onopenview?.()}>查看全部 <ArrowUpRight size={12} /></button>
  </footer>
</article>

<style>
  .overview-card {
    display: flex;
    flex-direction: column;
    height: 410px;
    min-width: 0;
    border: 1px solid var(--border);
    border-radius: 12px;
    overflow: hidden;
    background: var(--card);
    transition: opacity 0.15s, border-color 0.15s;
  }
  .overview-card.dragging { opacity: 0.4; border-style: dashed; }
  .card-header { display: flex; align-items: center; gap: 9px; padding: 15px 12px 15px 6px; border-bottom: 1px solid var(--border); }
  .drag-handle { display: grid; place-items: center; width: 22px; min-width: 22px; height: 34px; padding: 0; color: var(--muted-foreground); opacity: 0.55; cursor: grab; touch-action: none; border-radius: 4px; }
  .drag-handle:hover, .drag-handle:focus-visible { opacity: 1; background: var(--accent); }
  .drag-handle:active { cursor: grabbing; }
  .source-icon { display: grid; place-items: center; width: 31px; height: 31px; border: 1px solid var(--border); border-radius: 8px; color: var(--foreground); background: var(--background); flex: none; }
  .card-heading { flex: 1; min-width: 0; }
  .card-heading h2 { margin: 0 0 3px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--foreground); font-size: 12px; font-weight: 600; }
  .card-heading > span { font-size: 10px; color: var(--muted-foreground); }
  .unread-count { font-size: 10px; color: var(--muted-foreground); font-variant-numeric: tabular-nums; }
  .card-actions { display: flex; gap: 1px; }
  .icon-button { display: grid; place-items: center; width: 25px; height: 28px; color: var(--muted-foreground); padding: 0; border-radius: 5px; }
  .icon-button:hover { color: var(--foreground); background: var(--accent); }
  .card-content { flex: 1; min-height: 0; overflow: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: var(--border) transparent; }
  .message-list { padding: 1px 0; }
  .message { display: flex; align-items: flex-start; gap: 10px; width: 100%; padding: 13px 15px; text-align: left; border-bottom: 1px solid color-mix(in srgb, var(--border) 60%, transparent); }
  .message:last-child { border-bottom: 0; }
  .message:hover { background: color-mix(in srgb, var(--accent) 50%, var(--card)); }
  .message:focus-visible { outline-offset: -2px; }
  .message-number { padding-top: 2px; font-size: 10px; font-variant-numeric: tabular-nums; color: var(--muted-foreground); opacity: 0.65; }
  .message-number.unread { color: var(--foreground); opacity: 1; }
  .message-body { flex: 1; min-width: 0; }
  .message-body > strong { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; color: var(--foreground); font-size: 12px; line-height: 1.6; font-weight: 500; overflow-wrap: anywhere; }
  .message.read .message-body > strong { color: var(--muted-foreground); font-weight: 400; }
  .message-meta { display: flex; align-items: center; gap: 7px; min-width: 0; min-height: 13px; margin-top: 6px; color: var(--muted-foreground); font-size: 9px; }
  .message-source { max-width: 55%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .message-meta time { white-space: nowrap; }
  .message :global(.open-arrow) { margin-top: 4px; color: var(--muted-foreground); opacity: 0; }
  .message:hover :global(.open-arrow), .message:focus-visible :global(.open-arrow) { opacity: 1; }
  .card-footer { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 11px 15px; border-top: 1px solid var(--border); color: var(--muted-foreground); font-size: 10px; }
  .card-footer > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .card-footer button { display: flex; align-items: center; gap: 5px; flex: none; padding: 3px 0 3px 5px; color: var(--foreground); font-size: 10px; }
  .card-footer button:hover { text-decoration: underline; text-underline-offset: 3px; }
  .card-state { min-height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; text-align: center; color: var(--muted-foreground); }
  .card-state strong { font-size: 12px; font-weight: 500; color: var(--foreground); }
  .card-state p { max-width: 250px; margin: -4px 0 0; font-size: 11px; line-height: 1.8; overflow-wrap: anywhere; }
  .retry { padding: 5px 12px; background: var(--accent); color: var(--foreground); border: 1px solid var(--border); border-radius: 5px; font-size: 11px; }
  .skeleton { padding: 6px 17px; }
  .skeleton > div { padding: 16px 0; border-bottom: 1px solid var(--border); }
  .skeleton span, .skeleton small { display: block; height: 10px; border-radius: 3px; background: var(--muted); }
  .skeleton span { width: 88%; }
  .skeleton small { width: 38%; height: 7px; margin-top: 10px; }
  @media (prefers-reduced-motion: reduce) { .overview-card { transition: none; } }
</style>
