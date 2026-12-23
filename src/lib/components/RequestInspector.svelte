<script>
  import { Check, ChevronDown } from "lucide-svelte";

  const STATUS_LABELS = {
    pending: "连接中",
    streaming: "接收中",
    success: "完成",
    error: "失败",
  };

  let { requests = [], rightInset = 0, title = "AI 订阅总结", onclose } = $props();

  let selectedId = $state(/** @type {string | null} */ (null));
  let tab = $state("body");
  let copied = $state("");
  let menuOpen = $state(false);
  let pos = $state({
    x: typeof window !== "undefined" ? Math.max(12, window.innerWidth - 650) : 240,
    y: 72,
  });

  $effect(() => {
    if (typeof window === "undefined") return;
    const panelWidth = Math.min(620, Math.max(360, window.innerWidth - rightInset - 24));
    const maxLeft = Math.max(12, window.innerWidth - rightInset - panelWidth - 12);
    if (rightInset > 0 && pos.x > maxLeft) {
      pos = { ...pos, x: maxLeft };
    }
  });

  /** @type {{ x: number, y: number, left: number, top: number } | null} */
  let drag = null;

  let current = $derived(
    (selectedId ? requests.find((r) => r.id === selectedId) : null) ??
      requests[requests.length - 1] ??
      null,
  );

  let kvEntries = $derived.by(() => {
    /** @type {Array<{ id: string, status: "initial" | "unchanged" | "changed", label: string }>} */
    const out = [];
    let prevPrefix = "";
    for (const r of requests) {
      const msgs = Array.isArray(r.body?.messages) ? r.body.messages : [];
      const prefix = JSON.stringify(msgs.slice(0, 1));
      if (!prevPrefix) {
        out.push({ id: r.id, status: "initial", label: "KV Cache 首次" });
      } else if (prefix === prevPrefix) {
        out.push({ id: r.id, status: "unchanged", label: "KV Cache 未变" });
      } else {
        out.push({ id: r.id, status: "changed", label: "KV Cache 变化" });
      }
      prevPrefix = prefix;
    }
    return out;
  });

  let currentKv = $derived(current ? kvEntries.find((e) => e.id === current.id) : null);

  let content = $derived.by(() => {
    if (!current) return {};
    if (tab === "kv") return kvEntries;
    if (tab === "response") {
      return current.response ?? { info: "暂无模型回复（请求尚未完成或失败）" };
    }
    if (tab === "headers") return current.headers ?? {};
    if (tab === "tools") return current.body?.tools ?? [];
    if (tab === "messages") return current.body?.messages ?? [];
    return current.body ?? {};
  });

  function startDrag(event) {
    const target = event.target;
    if (target instanceof Element && target.closest("button")) return;
    drag = { x: event.clientX, y: event.clientY, left: pos.x, top: pos.y };
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function moveDrag(event) {
    if (!drag) return;
    pos = {
      x: Math.max(0, Math.min(window.innerWidth - 140, drag.left + event.clientX - drag.x)),
      y: Math.max(0, Math.min(window.innerHeight - 60, drag.top + event.clientY - drag.y)),
    };
  }

  function endDrag() {
    drag = null;
  }

  function copyJson() {
    navigator.clipboard
      .writeText(JSON.stringify(content, null, 2))
      .then(() => {
        copied = "已复制";
        setTimeout(() => (copied = ""), 1500);
      })
      .catch(() => {
        copied = "复制失败";
      });
  }

  function formatRequestLabel(r) {
    const time = new Date(r.at).toLocaleTimeString();
    return `${time} · 第 ${r.step} 步 · ${STATUS_LABELS[r.status] || r.status}`;
  }
</script>

<section
  class="request-inspector"
  aria-label="请求查看窗口"
  style={`left: ${pos.x}px; top: ${pos.y}px;`}
>
  <header
    class="inspector-header"
    role="presentation"
    onpointerdown={startDrag}
    onpointermove={moveDrag}
    onpointerup={endDrag}
    onpointercancel={endDrag}
  >
    <div class="inspector-title">
      <strong>请求查看</strong>
      <span>拖动窗口</span>
    </div>
    <button type="button" class="inspector-close" onclick={() => onclose?.()}>关闭</button>
  </header>

  <div class="inspector-session">{title} · {requests.length} 次请求</div>

  {#if !current}
    <p class="inspector-empty">发送消息后，这里显示实际提交的请求参数、上下文消息与回复详情。</p>
  {:else}
    <div class="inspector-selector">
      <span class="sel-label">请求</span>
      <div class="sel-dropdown">
        <button
          type="button"
          class="sel-trigger"
          onclick={() => (menuOpen = !menuOpen)}
          aria-expanded={menuOpen}
        >
          <span>{formatRequestLabel(current)}</span>
          <ChevronDown size={13} />
        </button>
        {#if menuOpen}
          <div class="sel-menu" role="listbox">
            {#each [...requests].reverse() as r (r.id)}
              <button
                type="button"
                class="sel-option"
                class:selected={r.id === current.id}
                onclick={() => {
                  selectedId = r.id;
                  copied = "";
                  menuOpen = false;
                }}
              >
                <span>{formatRequestLabel(r)}</span>
                {#if r.id === current.id}
                  <Check size={13} />
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>
      <button
        type="button"
        class="follow-btn"
        class:active={selectedId === null}
        onclick={() => (selectedId = null)}
      >
        跟随最新
      </button>
    </div>

    <div class="request-meta">
      <code class="meta-url">{current.method} {current.url}</code>
      <div class="request-meta-row">
        <span>
          {STATUS_LABELS[current.status] || current.status}
          {current.statusCode ? ` · HTTP ${current.statusCode}` : ""}
          {current.durationMs !== undefined ? ` · ${current.durationMs} ms` : ""}
        </span>
        {#if currentKv}
          <span class={`kv-badge ${currentKv.status}`}>{currentKv.label}</span>
        {/if}
      </div>
      {#if current.error}
        <p class="meta-error" role="alert">{current.error}</p>
      {/if}
    </div>

    <div class="inspector-tabs" role="tablist" aria-label="请求内容">
      <div class="tabs-left">
        {#each [["body", "完整参数"], ["messages", "消息"], ["tools", "Tools"], ["headers", "请求头"], ["response", "回复"], ["kv", "KV Cache"]] as [key, label] (key)}
          <button
            type="button"
            role="tab"
            aria-selected={tab === key}
            class="tab-btn"
            class:active={tab === key}
            onclick={() => {
              tab = key;
              copied = "";
            }}
          >
            {label}
          </button>
        {/each}
      </div>
      <button type="button" class="copy-btn" onclick={copyJson}>{copied || "复制"}</button>
    </div>

    <pre class="inspector-json">{JSON.stringify(content, null, 2)}</pre>
  {/if}

  <footer class="inspector-footer">
    认证与自定义请求头的值已隐藏；请求正文和模型回复完整显示。
  </footer>
</section>

<style>
  .request-inspector {
    position: fixed;
    z-index: 45;
    width: 620px;
    max-width: calc(100vw - 24px);
    max-height: calc(100vh - 96px);
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--card);
    color: var(--foreground);
    box-shadow: var(--shadow-soft);
    overflow: hidden;
    animation: inspectorIn var(--motion-duration-enter) var(--motion-ease);
  }
  @keyframes inspectorIn {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.975);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .inspector-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
    cursor: grab;
    user-select: none;
  }
  .inspector-header:active {
    cursor: grabbing;
  }
  .inspector-title {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .inspector-title strong {
    font-size: 14px;
    font-weight: 600;
  }
  .inspector-title span {
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .inspector-close {
    padding: 4px 10px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .inspector-close:hover {
    background: var(--accent);
    color: var(--foreground);
  }

  .inspector-session {
    padding: 10px 16px 6px;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .inspector-empty {
    padding: 28px 16px;
    margin: 0;
    text-align: center;
    font-size: 13px;
    color: var(--muted-foreground);
  }

  .inspector-selector {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 16px 10px;
  }
  .sel-label {
    font-size: 12px;
    color: var(--muted-foreground);
    flex-shrink: 0;
  }
  .sel-dropdown {
    position: relative;
    flex: 1;
    min-width: 0;
  }
  .sel-trigger {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: 9999px;
    background: var(--surface-low);
    color: var(--foreground);
    font-size: 12px;
  }
  .sel-menu {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 6px);
    z-index: 10;
    max-height: 200px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--card);
    box-shadow: var(--shadow-soft);
  }
  .sel-option {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px;
    border-radius: 6px;
    font-size: 12px;
    color: var(--foreground);
    text-align: left;
  }
  .sel-option:hover {
    background: var(--accent);
  }
  .sel-option.selected {
    background: var(--hub-tint);
    color: var(--hub-accent);
    font-weight: 600;
  }
  .follow-btn {
    padding: 5px 10px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--muted-foreground);
    flex-shrink: 0;
  }
  .follow-btn:hover,
  .follow-btn.active {
    background: var(--secondary);
    color: var(--foreground);
  }

  .request-meta {
    padding: 4px 16px 10px;
    display: grid;
    gap: 6px;
  }
  .meta-url {
    font-family: Consolas, monospace;
    font-size: 12px;
    color: var(--foreground);
    overflow-wrap: anywhere;
  }
  .request-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .kv-badge {
    padding: 3px 9px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    background: var(--muted);
    color: var(--muted-foreground);
  }
  .kv-badge.unchanged {
    background: var(--success-subtle);
    color: var(--success);
  }
  .kv-badge.changed {
    background: hsl(38 92% 50% / 0.16);
    color: #d97706;
  }
  .meta-error {
    margin: 0;
    font-size: 12px;
    color: var(--destructive);
  }

  .inspector-tabs {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 16px 10px;
  }
  .tabs-left {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }
  .tab-btn {
    padding: 5px 11px;
    border-radius: 8px;
    font-size: 12px;
    color: var(--muted-foreground);
    transition: background-color var(--motion-duration-fast) var(--motion-ease), color var(--motion-duration-fast) var(--motion-ease);
  }
  .tab-btn:hover {
    color: var(--foreground);
    background: var(--accent);
  }
  .tab-btn.active {
    background: var(--secondary);
    color: var(--foreground);
    font-weight: 600;
  }
  .copy-btn {
    padding: 5px 10px;
    border-radius: 6px;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .copy-btn:hover {
    background: var(--accent);
    color: var(--foreground);
  }

  .inspector-json {
    flex: 1;
    min-height: 180px;
    max-height: 360px;
    overflow: auto;
    margin: 0;
    padding: 14px 16px;
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    background: var(--muted);
    font-family: Consolas, monospace;
    font-size: 12px;
    line-height: 1.55;
    color: var(--foreground);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .inspector-footer {
    padding: 8px 16px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
</style>
