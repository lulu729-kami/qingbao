<script>
  import { listen } from "@tauri-apps/api/event";
  import { ArrowLeft, ArrowRight, Check, Copy, ExternalLink, Home, RefreshCw, Star } from "lucide-svelte";
  import { command, desktop, errorMessage } from "../api.js";

  let { overlayOpen = false, starred = false, onbookmark, onnotify } = $props();
  let host = $state(null);
  let loading = $state(true);
  let error = $state("");
  let currentUrl = $state("https://linux.do/");
  let urlInput = $state("https://linux.do/");
  let copied = $state(false);

  function nav(action, url) {
    if (!desktop) return;
    command("linuxdo_nav", { action, url }).catch((cause) => onnotify?.(errorMessage(cause)));
  }

  function submitUrl(event) {
    event.preventDefault();
    let target = urlInput.trim();
    if (!target) return;
    if (!/^https?:\/\//i.test(target)) target = `https://${target}`;
    nav("goto", target);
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

    const measure = () => {
      const rect = el.getBoundingClientRect();
      return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
    };

    const position = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (disposed) return;
        command("position_linuxdo_site", measure()).catch(() => {});
      });
    };

    async function open() {
      const stopLoad = await listen("linuxdo-embed-loaded", () => {
        if (!disposed) {
          loading = false;
          error = "";
        }
      });
      const stopUrl = await listen("linuxdo-embed-url", ({ payload }) => {
        if (!disposed && typeof payload === "string" && payload) {
          currentUrl = payload;
          urlInput = payload;
        }
      });
      if (disposed) {
        stopLoad();
        stopUrl();
        return;
      }
      stops.push(stopLoad, stopUrl);

      await command("show_linuxdo_site", measure());
      await command("set_linuxdo_site_visible", { visible: !overlayOpen });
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
      command("set_linuxdo_site_visible", { visible: false }).catch(() => {});
    };
  });

  $effect(() => {
    if (!desktop) return;
    command("set_linuxdo_site_visible", { visible: !overlayOpen }).catch(() => {});
  });
</script>

<div class="linuxdo-shell">
  <div class="linuxdo-nav-bar">
    <button class="action-icon" title="上一页" aria-label="上一页" onclick={() => nav("back")}><ArrowLeft size={15} /></button>
    <button class="action-icon" title="下一页" aria-label="下一页" onclick={() => nav("forward")}><ArrowRight size={15} /></button>
    <button class="action-icon" title="刷新" aria-label="刷新" onclick={() => nav("reload")}><RefreshCw size={14} /></button>
    <button class="action-icon" title="回到首页" aria-label="回到首页" onclick={() => nav("goto", "https://linux.do/")}><Home size={14} /></button>
    <form class="linuxdo-url-form" onsubmit={submitUrl}>
      <input
        class="linuxdo-url-input"
        type="text"
        aria-label="当前网页链接"
        bind:value={urlInput}
        onfocus={(e) => e.currentTarget.select()}
      />
    </form>
    {#if onbookmark}
      <button
        class="action-icon"
        title={starred ? "已收藏（点击取消）" : "加入收藏夹"}
        aria-label={starred ? "取消收藏" : "加入收藏夹"}
        onclick={() => onbookmark?.({ title: "", url: currentUrl })}
      >
        <Star size={14} fill={starred ? "currentColor" : "none"} />
      </button>
    {/if}
    <button class="action-icon" title="复制当前链接" aria-label="复制当前链接" onclick={copyUrl}>
      {#if copied}<Check size={14} />{:else}<Copy size={14} />{/if}
    </button>
    <button class="action-icon" title="在系统浏览器中打开" aria-label="在系统浏览器中打开" onclick={() => command("open_external", { url: currentUrl }).catch(() => {})}>
      <ExternalLink size={14} />
    </button>
  </div>
  <div class="linuxdo-stage" bind:this={host}>
    {#if loading}
      <div class="linuxdo-hint">正在加载 LINUX DO…</div>
    {:else if error}
      <div class="linuxdo-hint">{error}</div>
    {/if}
  </div>
</div>

<style>
  .linuxdo-shell {
    display: flex;
    flex-direction: column;
    flex: 1;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
  }
  .linuxdo-nav-bar {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 36px;
    padding: 0 12px;
    border-bottom: 1px solid var(--border);
    background: var(--background);
    flex-shrink: 0;
  }
  .linuxdo-nav-bar .action-icon {
    width: 28px;
    height: 28px;
  }
  .linuxdo-url-form {
    flex: 1;
    min-width: 0;
    margin: 0 6px;
  }
  .linuxdo-url-input {
    width: 100%;
    height: 26px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: 9999px;
    background: var(--muted);
    color: var(--foreground);
    font-size: 12px;
    font-family: Consolas, "Microsoft YaHei UI", sans-serif;
    outline: none;
  }
  .linuxdo-url-input:focus {
    border-color: var(--ring);
    background: var(--background);
  }
  .linuxdo-stage {
    position: relative;
    flex: 1;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .linuxdo-hint {
    display: grid;
    place-items: center;
    height: 100%;
    font-size: 13px;
    color: var(--muted-foreground);
  }
</style>
