<script>
  import { onDestroy, tick } from "svelte";
  import {
    ArrowLeft,
    BookOpen,
    Check,
    Clock3,
    Copy,
    ExternalLink,
    Headphones,
    Languages,
    LoaderCircle,
    Play,
    Plus,
    RefreshCw,
    Rss,
    Star,
    Upload,
    Video,
    X,
  } from "lucide-svelte";
  import Button from "./ui/Button.svelte";
  import { readableDate } from "../format.js";
  import { listen } from "@tauri-apps/api/event";
  import { command, errorMessage } from "../api.js";
  import { hasEnglishParagraphs, restoreTranslations, translateElement } from "../translate.js";
  import { enhanceJuyaNavigation, handleArticleLink } from "../article-navigation.js";

  let {
    entry = null,
    embedEntry = null,
    overlayOpen = false,
    detailLoading = false,
    desktop = false,
    busy = false,
    onstate = undefined,
    onexternal = undefined,
    onbilibili = undefined,
    onprogress = undefined,
    onrestore = undefined,
    onnotify = undefined,
    onadd = undefined,
    onimport = undefined,
    onback = undefined,
    onembedclose = undefined,
  } = $props();

  function readerLink(event) {
    handleArticleLink(event, articleBody, entry?.url, onexternal);
  }

  let copiedUrl = $state(false);
  async function copyReaderUrl(url) {
    if (!url) return;
    try {
      await navigator.clipboard.writeText(url);
      copiedUrl = true;
      setTimeout(() => (copiedUrl = false), 1500);
    } catch {
      onnotify?.("复制链接失败");
    }
  }

  let articleZoom = $state(1);

  // Bind a non-passive listener only to the RSS content pane. The embedded
  // browser handles Ctrl+wheel itself through WebView2's native zoom control.
  function readerZoom(node) {
    let zoomVersion = 0;
    async function wheel(event) {
      if (overlayOpen || !event.ctrlKey || !Number.isFinite(event.deltaY) || !event.deltaY) return;
      event.preventDefault();
      const previous = articleZoom;
      const next = Math.min(3, Math.max(0.5,
        Math.round((previous + (event.deltaY < 0 ? 0.1 : -0.1)) * 10) / 10,
      ));
      if (previous === next) return;
      const version = ++zoomVersion;
      const offset = Math.max(0, event.clientY - node.getBoundingClientRect().top);
      const position = node.scrollTop + offset;
      articleZoom = next;
      await tick();
      if (version === zoomVersion && node.isConnected) {
        node.scrollTop = position * (next / previous) - offset;
      }
    }
    node.addEventListener("wheel", wheel, { passive: false });
    return {
      destroy() {
        zoomVersion++;
        node.removeEventListener("wheel", wheel);
      },
    };
  }

  let embedHost = $state(null);
  let embedLoading = $state(false);
  let embedError = $state("");
  let embedAttempt = $state(0);
  let embedVersion = 0;
  let embedTranslateState = $state("off");
  $effect(() => {
    const source = embedEntry;
    const host = embedHost;
    embedAttempt;
    if (!source || !host || !desktop) return;
    const version = ++embedVersion;
    let disposed = false;
    let timeout;
    let frame = 0;
    let observer;
    const stops = [];
    const active = () => !disposed && version === embedVersion;
    const measure = () => {
      const rect = host.getBoundingClientRect();
      return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
    };
    const loading = () => {
      if (!active()) return;
      embedTranslateState = "off";
      embedLoading = true;
      embedError = "";
      clearTimeout(timeout);
      timeout = setTimeout(() => {
        if (!active()) return;
        embedLoading = false;
        embedError = "页面加载较慢，可重试或在系统浏览器中打开";
      }, 25000);
    };
    const loaded = () => {
      if (!active()) return;
      clearTimeout(timeout);
      embedLoading = false;
      embedError = "";
    };
    const position = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (!active()) return;
        command("position_embedded_site", measure()).catch((cause) => {
          if (active()) embedError = errorMessage(cause);
        });
      });
    };
    loading();
    async function open() {
      const listeners = /** @type {Array<[string, () => void]>} */ ([
        ["site-embed-loading", loading],
        ["site-embed-loaded", loaded],
      ]);
      for (const [name, handler] of listeners) {
        const stop = await listen(name, handler);
        if (!active()) {
          stop();
          return;
        }
        stops.push(stop);
      }
      const stopTranslation = await listen("site-translation-state", ({ payload }) => {
        if (!active()) return;
        const status = /** @type {{state: string, message?: string}} */ (payload);
        embedTranslateState = status.state;
        if (status.message) onnotify?.(status.message);
      });
      if (!active()) {
        stopTranslation();
        return;
      }
      stops.push(stopTranslation);
      if (!active()) return;
      await command("show_embedded_site", { url: source.url, ...measure() });
      // A dialog may have opened while the native browser was being created.
      // Reapply the latest visibility without navigating or recreating the page.
      await command("set_embedded_site_visible", {
        visible: Boolean(embedEntry) && !overlayOpen,
      });
      if (!active()) return;
      observer = new ResizeObserver(position);
      observer.observe(host);
      window.addEventListener("resize", position);
      position();
    }
    open().catch((cause) => {
      if (!active()) return;
      clearTimeout(timeout);
      embedLoading = false;
      embedError = errorMessage(cause);
      onnotify?.(embedError);
    });
    return () => {
      disposed = true;
      clearTimeout(timeout);
      cancelAnimationFrame(frame);
      observer?.disconnect();
      window.removeEventListener("resize", position);
      stops.forEach((stop) => stop());
    };
  });

  $effect(() => {
    if (!desktop) return;
    // Native child webviews sit above DOM dialogs, regardless of CSS z-index.
    command("set_embedded_site_visible", {
      visible: Boolean(embedEntry) && !overlayOpen,
    }).catch((cause) => onnotify?.(errorMessage(cause)));
  });

  onDestroy(() => {
    if (desktop) {
      command("set_embedded_site_visible", { visible: false }).catch(() => {});
    }
  });

  // Alt+E toggles bilingual translation of the open article: each translated
  // paragraph is inserted below its original (never replacing it) in the
  // translation green, through the free Google Translate pipeline.
  let articleBody = $state(null);
  $effect(() => {
    const body = articleBody;
    const url = entry?.url;
    entry?.contentHtml;
    if (body && url) enhanceJuyaNavigation(body, url);
  });
  let titleElement = $state(null);
  let translateState = $state("off"); // "off" | "loading" | "on"
  let translateToken = 0;
  let translationController;
  let autoTranslatedEntry = null;
  const translationEntryId = $derived(entry?.id);

  // Switching entries rebuilds the body DOM ({@html} wipes inserted nodes),
  // but the title <h1> persists, so its translations must be removed
  // explicitly. Bumping the token also discards an in-flight run's results.
  $effect(() => {
    translationEntryId;
    autoTranslatedEntry = null;
    translateToken += 1;
    translateState = "off";
    const body = articleBody;
    const title = titleElement;
    restoreTranslations(body);
    restoreTranslations(title);
    return () => {
      translationController?.abort();
      translateToken += 1;
      restoreTranslations(body);
      restoreTranslations(title);
    };
  });

  // Run once after the visible article DOM is ready. Manual off stays off
  // until another article is opened, and stale requests are aborted above.
  $effect(() => {
    const id = entry?.id;
    entry?.contentHtml;
    const body = articleBody;
    const title = titleElement;
    if (!id || !body || !desktop || embedEntry || overlayOpen) return;
    let disposed = false;
    tick().then(() => {
      if (disposed || autoTranslatedEntry === id) return;
      autoTranslatedEntry = id;
      if (hasEnglishParagraphs(body) || hasEnglishParagraphs(title)) toggleTranslation();
    });
    return () => { disposed = true; };
  });

  async function toggleTranslation() {
    if (embedEntry) {
      try {
        await command("toggle_embedded_translation");
      } catch (cause) {
        onnotify?.(errorMessage(cause));
      }
      return;
    }
    if (!entry) return;
    if (translateState === "loading") return;
    if (translateState === "on") {
      restoreTranslations(articleBody);
      restoreTranslations(titleElement);
      translateState = "off";
      return;
    }
    translateState = "loading";
    const token = ++translateToken;
    translationController = new AbortController();
    const options = { signal: translationController.signal };
    try {
      const [titleRun, bodyRun] = await Promise.all([
        translateElement(titleElement, options),
        translateElement(articleBody, options),
      ]);
      if (token !== translateToken) return;
      if (titleRun.total + bodyRun.total === 0) {
        translateState = "off";
        onnotify?.("没有检测到需要翻译的外文段落。");
        return;
      }
      const cause = titleRun.error || bodyRun.error;
      if (titleRun.translated + bodyRun.translated === 0) {
        translateState = "off";
        onnotify?.(cause ? errorMessage(cause) : "没有需要显示的新译文，原文已是中文或译文与原文相同。");
        return;
      }
      translateState = "on";
      if (titleRun.failed + bodyRun.failed > 0) {
        onnotify?.(`部分段落未翻译：${errorMessage(cause)}`);
      }
    } catch (cause) {
      if (token !== translateToken) return;
      restoreTranslations(articleBody);
      restoreTranslations(titleElement);
      translateState = "off";
      onnotify?.(errorMessage(cause));
    }
  }

  function handleHotkeys(event) {
    if (
      overlayOpen || event.defaultPrevented || event.repeat || !event.altKey ||
      event.ctrlKey || event.metaKey || event.shiftKey || event.code !== "KeyE" ||
      (!entry && !embedEntry)
    ) return;
    if (
      event.target instanceof HTMLElement &&
      (event.target.isContentEditable ||
        ["INPUT", "TEXTAREA", "SELECT"].includes(event.target.tagName))
    )
      return;
    event.preventDefault();
    toggleTranslation();
  }
</script>

<main class="reader">
  {#if embedEntry}
    <div class="toolbar is-embed">
      <div class="embed-status" role="status" aria-live="polite" title={embedError}>
        {#if embedLoading}
          <LoaderCircle size={13} class="spin" /><span>正在加载页面…</span>
        {:else if embedError}
          <span class="embed-message">{embedError}</span>
        {/if}
      </div>
      <div class="actions ghost-actions">
        <button
          class="icon-btn translation-button"
          class:toggled={embedTranslateState === "on"}
          title={embedTranslateState === "on" ? "关闭双语翻译（Alt+E）" : "开启双语翻译（Alt+E）"}
          aria-label="网页双语翻译"
          aria-keyshortcuts="Alt+E"
          aria-pressed={embedTranslateState === "on"}
          disabled={!desktop || embedLoading || embedTranslateState === "loading"}
          onclick={toggleTranslation}
        >
          {#if embedTranslateState === "loading"}
            <LoaderCircle size={17} class="spin" />
          {:else}
            <Languages size={17} />
          {/if}
        </button>
        <button
          class="icon-btn"
          class:toggled={embedEntry.starred}
          title={embedEntry.starred ? "取消收藏" : "收藏"}
          onclick={() => onstate?.("starred")}
        >
          <Star size={16} fill={embedEntry.starred ? "currentColor" : "none"} />
        </button>
        <button
          class="icon-btn"
          class:toggled={embedEntry.later}
          title={embedEntry.later ? "移出稍后看" : "稍后看"}
          onclick={() => onstate?.("later")}
        >
          <Clock3 size={16} />
        </button>
        <button
          class="icon-btn"
          class:toggled={!embedEntry.read}
          title={embedEntry.read ? "标记未读" : "标记已读"}
          onclick={() => onstate?.("read")}
        >
          <Check size={17} />
        </button>
        <button
          class="icon-btn"
          title="重新加载页面"
          onclick={() => (embedAttempt += 1)}
        >
          <RefreshCw size={15} />
        </button>
        <button
          class="icon-btn"
          title="复制链接"
          onclick={() => copyReaderUrl(embedEntry.url)}
        >
          {#if copiedUrl}<Check size={15} />{:else}<Copy size={15} />{/if}
        </button>
        <button
          class="icon-btn"
          title="在系统浏览器中打开"
          onclick={() => onexternal?.(embedEntry.url)}
        >
          <ExternalLink size={16} />
        </button>
        <span class="divider"></span>
        <button
          class="icon-btn"
          title="关闭内嵌浏览"
          onclick={() => onembedclose?.()}
        >
          <X size={16} />
        </button>
      </div>
    </div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="embed" bind:this={embedHost} aria-busy={embedLoading}></div>
  {:else if entry}
    <div class="toolbar is-floating">
      <div class="actions ghost-actions">
        <button
          class="icon-btn zoom-button"
          title="Ctrl + 滚轮缩放文章，点击恢复 100%"
          aria-label="恢复文章缩放为 100%"
          onclick={() => (articleZoom = 1)}
        >{Math.round(articleZoom * 100)}%</button>
        <button
          class="icon-btn translation-button"
          class:toggled={translateState === "on"}
          title={translateState === "on" ? "关闭双语翻译（Alt+E）" : "开启双语翻译（Alt+E）"}
          aria-label="文章双语翻译"
          aria-keyshortcuts="Alt+E"
          aria-pressed={translateState === "on"}
          disabled={translateState === "loading"}
          onclick={toggleTranslation}
        >
          {#if translateState === "loading"}
            <LoaderCircle size={17} class="spin" />
          {:else}
            <Languages size={17} />
          {/if}
        </button>
        <button
          class="icon-btn"
          class:toggled={entry.starred}
          title={entry.starred ? "取消收藏" : "收藏"}
          onclick={() => onstate?.("starred")}
        >
          <Star size={16} fill={entry.starred ? "currentColor" : "none"} />
        </button>
        <button
          class="icon-btn"
          class:toggled={entry.later}
          title={entry.later ? "移出稍后看" : "稍后看"}
          onclick={() => onstate?.("later")}
        >
          <Clock3 size={16} />
        </button>
        <button
          class="icon-btn"
          class:toggled={!entry.read}
          title={entry.read ? "标记未读" : "标记已读"}
          onclick={() => onstate?.("read")}
        >
          <Check size={17} />
        </button>
        <span class="divider"></span>
        <button
          class="icon-btn"
          title="复制原文链接"
          onclick={() => copyReaderUrl(entry.url)}
        >
          {#if copiedUrl}<Check size={15} />{:else}<Copy size={15} />{/if}
        </button>
        <button
          class="icon-btn"
          title="在浏览器中打开原文"
          onclick={() => onexternal?.(entry.url)}
        >
          <ExternalLink size={16} />
        </button>
        <span class="divider"></span>
        <button
          class="icon-btn"
          title="关闭阅读"
          aria-label="关闭阅读"
          onclick={() => onback?.()}
        >
          <X size={16} />
        </button>
      </div>
    </div>
    <div class="scroll" use:readerZoom>
      <article class="article" style:zoom={articleZoom}>
        <div class="meta">
          {entry.kind === "video"
            ? "视频"
            : entry.kind === "audio"
              ? "音频"
              : "文章"}<span>·</span>{readableDate(entry.publishedAt)}
        </div>
        <h1 bind:this={titleElement}>{entry.title}</h1>
        {#if entry.author}<p class="author">{entry.author}</p>{/if}
        {#key entry.id}
          {#if entry.bvid}
            <button
              class="bilibili-launch"
              onclick={() => onbilibili?.()}
              style={entry.coverUrl
                ? `background-image:linear-gradient(0deg,rgba(24,24,27,.82),rgba(24,24,27,.18)),url('${entry.coverUrl.replaceAll("'", "%27")}')`
                : ""}
            >
              <span class="play-circle">
                <Play size={24} fill="currentColor" />
              </span>
              <span>播放 B 站视频</span>
              <small>在独立播放器中打开</small>
            </button>
          {:else if entry.mediaUrl && entry.kind === "video"}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              class="video-player"
              controls
              preload="metadata"
              src={entry.mediaUrl}
              poster={entry.coverUrl || undefined}
              data-entry-id={entry.id}
              onloadedmetadata={(event) => onrestore?.(event)}
              ontimeupdate={(event) => onprogress?.(event)}
              onpause={(event) => onprogress?.(event, true)}
              onended={(event) => onprogress?.(event, true)}
              onerror={() =>
                onnotify?.("媒体暂时无法播放，可以尝试打开原网页。")}
            ></video>
          {:else if entry.mediaUrl && entry.kind === "audio"}
            <div class="audio-player">
              <Headphones size={22} />
              <audio
                controls
                preload="metadata"
                src={entry.mediaUrl}
                data-entry-id={entry.id}
                onloadedmetadata={(event) => onrestore?.(event)}
                ontimeupdate={(event) => onprogress?.(event)}
                onpause={(event) => onprogress?.(event, true)}
                onended={(event) => onprogress?.(event, true)}
                onerror={() =>
                  onnotify?.("音频暂时无法播放，可以尝试打开原网页。")}
              ></audio>
            </div>
          {/if}
        {/key}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="article-body" bind:this={articleBody} onclick={readerLink}>
          {@html entry.contentHtml || "<p>此订阅没有提供正文。</p>"}
        </div>
        {#if translateState === "loading"}
          <div class="translate-pill">
            <LoaderCircle size={13} class="spin" />翻译中…
          </div>
        {/if}
      </article>
    </div>
  {:else if detailLoading}
    <div class="state">
      <LoaderCircle size={24} class="spin" />
      <p>正在打开内容</p>
    </div>
  {:else}
    <div class="topline">
      <span>你的关注，安静汇集。</span>
      <span class="local-label"><span class="status-dot"></span>本地资料库</span>
    </div>
    <div class="welcome">
      <div class="symbol"><BookOpen size={40} strokeWidth={1.2} /></div>
      <h1>把时间，留给关心的事</h1>
      <p class="copy">
        订阅喜欢的创作者和网站。<br />读文章，看视频，以自己的节奏获取信息。
      </p>
      <div class="options">
        <button class="option" onclick={() => onadd?.("catalog")}>
          <span class="option-icon"><Rss size={20} /></span>
          <span class="option-text">
            <strong>发现订阅来源</strong><small>科技资讯、开发社区和 AI 动态</small>
          </span>
          <Plus size={16} />
        </button>
        <button class="option" onclick={() => onadd?.("bilibili")}>
          <span class="option-icon"><Video size={20} /></span>
          <span class="option-text">
            <strong>哔哩哔哩 UP 主</strong><small>关注新投稿，直接播放</small>
          </span>
          <Plus size={16} />
        </button>
      </div>
      <button
        class="import"
        onclick={() => onimport?.()}
        disabled={!desktop || busy}
      >
        <Upload size={13} />已有订阅列表？导入 OPML
      </button>
    </div>
    <footer class="welcome-footer">
      <span>一处订阅，随时回来。</span>
      <span>J / K 切换内容</span>
    </footer>
  {/if}
</main>

<svelte:window onkeydown={handleHotkeys} />

<style>
  :global(.reader) {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  .toolbar.is-embed {
    width: 100%;
    height: 40px;
    padding: 0 10px;
    justify-content: space-between;
    background: var(--card);
    border-bottom: 1px solid var(--border);
  }
  .toolbar.is-embed .ghost-actions {
    padding: 0;
    border: none;
    border-radius: 0;
    background: transparent;
    box-shadow: none;
  }
  .toolbar.is-embed .ghost-actions:hover,
  .toolbar.is-embed .ghost-actions:focus-within {
    background: transparent;
    box-shadow: none;
  }
  .toolbar.is-floating {
    position: absolute;
    top: 8px;
    right: 12px;
    z-index: 30;
    height: auto;
    padding: 0;
  }
  .ghost-actions {
    padding: 2px 4px;
    border-radius: 9999px;
    border: 1px solid var(--border);
    background: var(--card);
    opacity: 1;
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.16);
    transition:
      background-color 0.16s ease,
      border-color 0.16s ease,
      box-shadow 0.16s ease;
  }
  .ghost-actions:hover,
  .ghost-actions:focus-within {
    background: var(--card);
    border-color: var(--border);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.28);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-md);
    color: var(--muted-foreground);
    flex-shrink: 0;
    transition:
      background 0.14s,
      color 0.14s;
  }
  .icon-btn:hover {
    background: var(--accent);
    color: var(--accent-foreground);
  }
  .icon-btn.toggled {
    background: var(--accent);
    color: var(--foreground);
  }
  .translation-button {
    width: auto;
    gap: 6px;
    padding: 0 9px;
    font-size: 11px;
  }
  .zoom-button {
    width: auto;
    min-width: 42px;
    padding: 0 6px;
    font-size: 10px;
    font-variant-numeric: tabular-nums;
  }
  .translation-button:disabled {
    cursor: default;
    opacity: 0.6;
  }
  .divider {
    width: 1px;
    height: 16px;
    background: var(--border);
    margin: 0 8px;
  }

  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    scrollbar-width: none;
  }
  .embed {
    position: relative;
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .embed-status {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    max-width: 220px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .embed-status span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .embed-message {
    color: var(--foreground);
  }
  .article {
    max-width: 720px;
    margin: auto;
    padding: 40px 44px 64px;
  }
  .meta {
    display: flex;
    gap: 10px;
    margin-bottom: 16px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .article h1 {
    margin: 0 0 14px;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.55;
    letter-spacing: 0.3px;
    color: var(--foreground);
    overflow-wrap: anywhere;
  }
  .author {
    margin: 0 0 24px;
    font-size: 12px;
    color: var(--muted-foreground);
  }

  /* Bilingual translation (Alt+E): inserted paragraphs inherit the surrounding
     type styles and are marked by the green color alone. */
  .article :global(.tf-translation) {
    color: var(--translation-color, #45b989) !important;
  }

  .translate-pill {
    position: fixed;
    right: 26px;
    bottom: 22px;
    z-index: 40;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 7px 14px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--accent);
    color: var(--accent-foreground);
    font-size: 11px;
    pointer-events: none;
  }

.bilibili-launch {
    width: 100%;
    aspect-ratio: 16/9;
    max-height: 410px;
    margin: 22px 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 11px;
    border-radius: var(--radius-lg);
    background: hsl(0 0% 10%);
    background-size: cover;
    background-position: center;
    color: hsl(0 0% 98%);
  }
  .bilibili-launch > span:nth-of-type(2) {
    font-size: 13px;
  }
  .bilibili-launch small {
    font-size: 10px;
    opacity: 0.65;
  }
  .play-circle {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    border: 1px solid hsl(0 0% 98% / 0.4);
    background: hsl(0 0% 98% / 0.1);
    padding-left: 3px;
  }

  .video-player {
    width: 100%;
    max-height: 480px;
    margin-top: 20px;
    border-radius: var(--radius-md);
    background: hsl(240 10% 3.9%);
  }
  .audio-player {
    display: flex;
    align-items: center;
    gap: 16px;
    margin: 22px 0;
    padding: 18px 20px;
    border-radius: var(--radius-lg);
    background: var(--muted);
    color: var(--muted-foreground);
  }
  .audio-player audio {
    width: 100%;
    height: 36px;
  }

  .state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    flex: 1;
    padding: 40px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .state p {
    margin: 0;
  }

  .topline {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 28px 30px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .local-label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 10px;
    color: var(--muted-foreground);
  }
  .status-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--ring);
  }

  .welcome {
    margin: auto;
    max-width: 470px;
    width: 100%;
    padding: 28px 34px 56px;
    text-align: center;
  }
  .symbol {
    display: grid;
    place-items: center;
    width: 84px;
    height: 84px;
    margin: 0 auto 28px;
    border-radius: 24px;
    background: var(--muted);
    color: var(--foreground);
    transform: rotate(-4deg);
  }
  .symbol :global(svg) {
    transform: rotate(4deg);
  }
  .welcome h1 {
    margin: 0 0 15px;
    font-size: 26px;
    font-weight: 600;
    letter-spacing: 2px;
    color: var(--foreground);
  }
  .copy {
    margin: 0 0 28px;
    font-size: 12px;
    line-height: 2;
    color: var(--muted-foreground);
  }
  .options {
    display: grid;
    gap: 10px;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 13px;
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--background);
    text-align: left;
    transition:
      background 0.14s,
      border-color 0.14s;
  }
  .option:hover {
    background: var(--accent);
  }
  .option > :global(svg) {
    color: var(--muted-foreground);
  }
  .option-icon {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: var(--radius-md);
    background: var(--muted);
    color: var(--foreground);
    flex-shrink: 0;
  }
  .option-text {
    flex: 1;
  }
  .option-text strong {
    display: block;
    font-size: 13px;
    font-weight: 500;
    color: var(--foreground);
  }
  .option-text small {
    display: block;
    margin-top: 4px;
    font-size: 10px;
    color: var(--muted-foreground);
  }
  .import {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin: 20px auto 0;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    font-size: 10px;
    color: var(--muted-foreground);
  }
  .import:hover:not(:disabled) {
    background: var(--accent);
    color: var(--foreground);
  }

  .welcome-footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 18px 30px;
    font-size: 10px;
    color: var(--muted-foreground);
  }

  @media (min-width: 1450px) {
    .article {
      padding-left: 64px;
      padding-right: 64px;
    }
    .welcome {
      max-width: 500px;
    }
  }
  @media (max-width: 1040px) {
    .toolbar {
      padding: 0 16px;
    }
    .topline {
      padding: 26px 20px;
    }
    .topline > span:first-child {
      display: none;
    }
    .article {
      padding: 28px 24px;
    }
    .article h1 {
      font-size: 21px;
    }
    .welcome {
      padding-left: 22px;
      padding-right: 22px;
    }
    .welcome h1 {
      font-size: 23px;
    }
    .welcome-footer {
      padding: 16px 20px;
    }
    .welcome-footer > span:last-child {
      display: none;
    }
  }
  @media (max-width: 830px) {
    .toolbar {
      height: 56px;
    }
    .article {
      padding: 26px;
    }
  }
  .translation-button{width:34px;min-width:34px;padding:0;justify-content:center}
</style>
