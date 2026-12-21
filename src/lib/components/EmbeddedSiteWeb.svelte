<script>
  import { listen } from "@tauri-apps/api/event";
  import {
    ArrowLeft,
    ArrowRight,
    Bookmark,
    Check,
    Copy,
    ExternalLink,
    Home,
    Languages,
    Plus,
    RefreshCw,
    Star,
    Trash2,
  } from "lucide-svelte";
  import { command, desktop, errorMessage } from "../api.js";
  import { isBookmarked, normalizeBookmarkUrl } from "../bookmarks.js";

  let {
    siteId = "hf-papers",
    homeUrl = "https://huggingface.co/papers/week/2026-W52",
    title = "Hugging Face Papers",
    overlayOpen = false,
    showBookmarkSidebar = false,
    bookmarks = [],
    starredArticles = [],
    onbookmarktoggle = undefined,
    onbookmarkremove = undefined,
    onunstararticle = undefined,
    onnotify = undefined,
  } = $props();

  let host = $state(null);
  let loading = $state(true);
  let error = $state("");
  let currentUrl = $state("");
  let urlInput = $state("");
  let copied = $state(false);
  let addTitle = $state("");
  let addUrl = $state("");

  $effect(() => {
    if (!currentUrl && homeUrl) {
      currentUrl = homeUrl;
      urlInput = homeUrl;
    }
  });

  let starred = $derived(isBookmarked(bookmarks, currentUrl));

  function nav(action, url) {
    if (!desktop) return;
    command("custom_site_nav", { siteId, action, url }).catch((cause) =>
      onnotify?.(errorMessage(cause)),
    );
  }

  function submitUrl(event) {
    event.preventDefault();
    const target = normalizeBookmarkUrl(urlInput);
    if (!target) return;
    currentUrl = target;
    urlInput = target;
    nav("goto", target);
  }

  function openBookmark(bm) {
    const target = normalizeBookmarkUrl(bm.url);
    if (!target) return;
    currentUrl = target;
    urlInput = target;
    nav("goto", target);
  }

  function submitAddBookmark(event) {
    event.preventDefault();
    const target = normalizeBookmarkUrl(addUrl);
    if (!target) return;
    if (!isBookmarked(bookmarks, target)) {
      onbookmarktoggle?.({ title: addTitle.trim(), url: target });
    }
    currentUrl = target;
    urlInput = target;
    nav("goto", target);
    addTitle = "";
    addUrl = "";
  }

  async function copyUrl() {
    try {
      await navigator.clipboard.writeText(currentUrl);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      onnotify?.("复制链接失败");
    }
  }

  $effect(() => {
    const el = host;
    if (!el || !desktop) return;
    let disposed = false;
    let frame = 0;
    let observer;
    const stops = [];
    const activeSiteId = siteId;
    const initialUrl = currentUrl || homeUrl;

    const measure = () => {
      const rect = el.getBoundingClientRect();
      return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
    };

    const position = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (disposed) return;
        command("position_custom_site", { siteId: activeSiteId, ...measure() }).catch(() => {});
      });
    };

    async function open() {
      const stopLoad = await listen("custom-site-embed-loaded", ({ payload }) => {
        if (!disposed && payload?.siteId === activeSiteId) {
          loading = false;
          error = "";
        }
      });
      const stopUrl = await listen("custom-site-embed-url", ({ payload }) => {
        if (!disposed && payload?.siteId === activeSiteId && typeof payload?.url === "string" && payload.url) {
          currentUrl = payload.url;
          urlInput = payload.url;
        }
      });
      if (disposed) {
        stopLoad();
        stopUrl();
        return;
      }
      stops.push(stopLoad, stopUrl);

      await command("show_custom_site", {
        siteId: activeSiteId,
        url: initialUrl,
        ...measure(),
      });
      await command("set_custom_site_visible", { siteId: activeSiteId, visible: !overlayOpen });
      if (disposed) return;
      loading = false;
      observer = new ResizeObserver(position);
      observer.observe(el);
      window.addEventListener("resize", position);
      position();
    }

    open().catch((cause) => {
      if (!disposed) {
        loading = false;
        error = errorMessage(cause);
        onnotify?.(error);
      }
    });

    return () => {
      disposed = true;
      cancelAnimationFrame(frame);
      observer?.disconnect();
      window.removeEventListener("resize", position);
      for (const stop of stops) stop();
      command("set_custom_site_visible", { siteId: activeSiteId, visible: false }).catch(() => {});
    };
  });

  $effect(() => {
    if (!desktop) return;
    command("set_custom_site_visible", { siteId, visible: !overlayOpen }).catch(() => {});
  });
</script>

<div class="embed-shell">
  {#if showBookmarkSidebar}
    <aside class="bm-sidebar" aria-label="网页收藏夹">
      <div class="bm-head">
        <Bookmark size={14} />
        <strong>网页收藏夹</strong>
        <span class="bm-count">{bookmarks.length}</span>
      </div>
      <form class="bm-add-form" onsubmit={submitAddBookmark}>
        <input
          type="text"
          class="bm-input"
          placeholder="名称（可选）"
          bind:value={addTitle}
        />
        <div class="bm-url-row">
          <input
            type="text"
            class="bm-input"
            placeholder="输入网址 https://..."
            bind:value={addUrl}
          />
          <button type="submit" class="bm-add-btn" title="添加并打开" aria-label="添加并打开">
            <Plus size={14} />
          </button>
        </div>
      </form>
      <div class="bm-list">
        {#each bookmarks as bm (bm.id)}
          <div class="bm-item" class:active={normalizeBookmarkUrl(currentUrl) === normalizeBookmarkUrl(bm.url)}>
            <button
              type="button"
              class="bm-item-btn"
              title={bm.url}
              onclick={() => openBookmark(bm)}
            >
              <strong>{bm.title}</strong>
              <small>{bm.url}</small>
            </button>
            <button
              type="button"
              class="bm-del-btn"
              title="移除收藏"
              aria-label="移除收藏"
              onclick={() => onbookmarkremove?.(bm.id)}
            >
              <Trash2 size={12} />
            </button>
          </div>
        {/each}
        {#if starredArticles.length > 0}
          <div class="bm-section-label">
            <Star size={12} />
            <span>已收藏文章 ({starredArticles.length})</span>
          </div>
          {#each starredArticles as art (art.id)}
            <div class="bm-item" class:active={art.url && normalizeBookmarkUrl(currentUrl) === normalizeBookmarkUrl(art.url)}>
              <button
                type="button"
                class="bm-item-btn"
                title={art.url || art.title}
                onclick={() => art.url && openBookmark({ url: art.url })}
              >
                <strong>{art.title}</strong>
                <small>{art.sourceTitle || art.url || ""}</small>
              </button>
              {#if onunstararticle}
                <button
                  type="button"
                  class="bm-del-btn"
                  title="取消文章收藏"
                  aria-label="取消文章收藏"
                  onclick={() => onunstararticle(art.id)}
                >
                  <Trash2 size={12} />
                </button>
              {/if}
            </div>
          {/each}
        {/if}
      </div>
    </aside>
  {/if}

  <div class="embed-main">
    <div class="embed-nav-bar">
      <button class="action-icon" title="上一页" aria-label="上一页" onclick={() => nav("back")}><ArrowLeft size={15} /></button>
      <button class="action-icon" title="下一页" aria-label="下一页" onclick={() => nav("forward")}><ArrowRight size={15} /></button>
      <button class="action-icon" title="刷新" aria-label="刷新" onclick={() => nav("reload")}><RefreshCw size={14} /></button>
      <button class="action-icon" title="回到首页" aria-label="回到首页" onclick={() => nav("goto", homeUrl)}><Home size={14} /></button>
      <form class="embed-url-form" onsubmit={submitUrl}>
        <input
          class="embed-url-input"
          type="text"
          aria-label="当前网页链接"
          bind:value={urlInput}
          onfocus={(e) => e.currentTarget.select()}
        />
      </form>
      <button
        class="action-icon"
        title="切换中文翻译（默认自动翻译英文页）"
        aria-label="切换中文翻译"
        onclick={() => desktop && command("custom_site_translate", { siteId }).catch((cause) => onnotify?.(errorMessage(cause)))}
      >
        <Languages size={14} />
      </button>
      <button
        class="action-icon"
        class:starred
        title={starred ? "已收藏（点击取消）" : "加入收藏夹"}
        aria-label={starred ? "取消收藏" : "加入收藏夹"}
        onclick={() => onbookmarktoggle?.({ title: "", url: currentUrl })}
      >
        <Star size={14} fill={starred ? "currentColor" : "none"} />
      </button>
      <button class="action-icon" title="复制当前链接" aria-label="复制当前链接" onclick={copyUrl}>
        {#if copied}<Check size={14} />{:else}<Copy size={14} />{/if}
      </button>
      <button class="action-icon" title="在系统浏览器中打开" aria-label="在系统浏览器中打开" onclick={() => command("open_external", { url: currentUrl }).catch(() => {})}>
        <ExternalLink size={14} />
      </button>
    </div>
    <div class="embed-stage" bind:this={host}>
      {#if !desktop}
        <div class="embed-hint">内嵌网页仅在桌面客户端可用</div>
      {:else if loading}
        <div class="embed-hint">正在加载 {title}…</div>
      {:else if error}
        <div class="embed-hint">{error}</div>
      {/if}
    </div>
  </div>
</div>

<style>
  .embed-shell {
    display: flex;
    flex: 1;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
  }
  .bm-sidebar {
    width: 230px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
    border-right: 1px solid var(--border);
    background: var(--background);
    overflow: hidden;
  }
  .bm-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--foreground);
  }
  .bm-count {
    margin-left: auto;
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--muted-foreground);
  }
  .bm-section-label {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-top: 8px;
    padding: 4px 2px 2px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--muted-foreground);
    border-top: 1px solid var(--border);
  }
  .bm-add-form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bm-url-row {
    display: flex;
    gap: 4px;
  }
  .bm-input {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--card);
    color: var(--foreground);
    font-size: 12px;
  }
  .bm-add-btn {
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--card);
    color: var(--foreground);
    cursor: pointer;
  }
  .bm-add-btn:hover {
    border-color: var(--foreground);
  }
  .bm-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bm-item {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--card);
  }
  .bm-item.active {
    border-color: #60a5fa;
    background: rgba(59, 130, 246, 0.14);
  }
  .bm-item-btn {
    flex: 1;
    min-width: 0;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
    color: var(--foreground);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .bm-item-btn strong {
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bm-item-btn small {
    font-size: 10.5px;
    color: var(--muted-foreground);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bm-del-btn {
    flex-shrink: 0;
    background: none;
    border: none;
    padding: 4px;
    color: var(--muted-foreground);
    cursor: pointer;
    opacity: 0.7;
  }
  .bm-del-btn:hover {
    color: var(--destructive);
    opacity: 1;
  }
  .embed-main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .embed-nav-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 36px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--background);
    flex-shrink: 0;
  }
  .embed-url-form {
    flex: 1;
    min-width: 0;
    margin: 0 6px;
  }
  .embed-url-input {
    width: 100%;
    height: 26px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--card);
    color: var(--foreground);
    font-size: 12px;
    outline: none;
  }
  .action-icon.starred {
    color: #f59e0b;
  }
  .embed-stage {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    background: #171717;
  }
  .embed-hint {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--muted-foreground);
    font-size: 13px;
  }
</style>
