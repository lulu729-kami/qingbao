<script>
  import {
    ArrowUp,
    Bot,
    Check,
    Compass,
    FileText,
    Globe,
    Link2,
    LoaderCircle,
    Square,
    Trash2,
    Wrench,
    X,
  } from "lucide-svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { command, errorMessage, streamAiChat } from "../api.js";
  import { getActiveAiConfig, getActiveProvider, loadAiStore } from "../ai-config.js";
  import { renderMarkdown } from "../markdown.js";

  let {
    desktop = false,
    floating = false,
    aiStore = $bindable(loadAiStore()),
    activeBrowserLabel = null,
    selectedEntry = null,
    onopenconfig = undefined,
    onclose = undefined,
  } = $props();

  let currentProvider = $derived(getActiveProvider(aiStore));
  let config = $derived(getActiveAiConfig(aiStore));

  /** @type {Array<{ id: string, role: "user" | "assistant", content: string, reasoning?: string, toolSteps?: Array<{ name: string, status: "running" | "done" | "error" }> }>} */
  let messages = $state([]);
  let inputText = $state("");
  let sending = $state(false);
  let abortCtrl = $state(/** @type {AbortController | null} */ (null));
  let scrollEl = $state(/** @type {HTMLElement | null} */ (null));

  const contextLabel = $derived(
    activeBrowserLabel === "linuxdo-embed"
      ? "已联动 · LINUX DO 浏览器"
      : activeBrowserLabel === "site-embed"
        ? "已联动 · 内嵌浏览器"
        : selectedEntry
          ? `当前文章 · ${selectedEntry.title}`
          : "后台浏览模式 · 可指定网址抓取",
  );

  const quickActions = $derived(
    activeBrowserLabel
      ? [
          {
            icon: FileText,
            title: "总结当前页面",
            desc: "提取核心内容与关键结论",
            prompt: "帮我查看当前页面内容并总结要点",
          },
          {
            icon: Link2,
            title: "提取帖子与链接",
            desc: "列出页面上的主要条目和跳转地址",
            prompt: "提取当前页面中的主要帖子或链接",
          },
        ]
      : [
          {
            icon: Compass,
            title: "抓取 LINUX DO",
            desc: "同步登录态并汇总最新热门话题",
            prompt: "帮我打开并抓取 https://linux.do/ 最新热门内容并总结",
          },
          {
            icon: Globe,
            title: "指定网址抓取",
            desc: "读取任意网页渲染后的 DOM 内容",
            prompt: "请告诉我你想抓取哪个网址，或者直接贴上链接",
            fillOnly: true,
          },
        ],
  );

  const DOCK_TOOLS = [
    {
      type: "function",
      function: {
        name: "read_current_browser",
        description:
          "直接读取用户当前在右侧/中间正在浏览的网页 DOM 内容与主要链接（无需重新打开，登录态完全同步）。当用户要求看当前页面、总结当前网页或查看当前帖子时优先调用此工具。",
        parameters: {
          type: "object",
          properties: {
            selector: {
              type: "string",
              description: "可选，CSS 选择器，仅提取匹配区域的文本和链接。",
            },
            extractMode: {
              type: "string",
              enum: ["readable", "html"],
              description: "可选，readable（默认）或 html。",
            },
          },
        },
      },
    },
    {
      type: "function",
      function: {
        name: "interact_current_browser",
        description:
          "直接在当前已打开的浏览器页面上执行 DOM 操作（click 点击、fill 填入输入框、scroll 滚动、query 按选择器提取），并返回操作后的最新页面内容。用户在界面上能实时看到页面变化。",
        parameters: {
          type: "object",
          properties: {
            action: {
              type: "string",
              enum: ["click", "fill", "scroll", "query"],
              description: "操作类型：click / fill / scroll / query。",
            },
            selector: {
              type: "string",
              description: "click 或 fill 时的 CSS 选择器。",
            },
            value: {
              type: "string",
              description: "fill 时填入的文本，或 scroll 时的纵向像素数（留空滚到底部）。",
            },
            extractSelector: {
              type: "string",
              description: "可选，操作后仅提取指定 CSS 选择器的内容。",
            },
            waitMs: {
              type: "integer",
              description: "可选，操作后等待渲染的毫秒数，默认 800。",
            },
          },
          required: ["action"],
        },
      },
    },
    {
      type: "function",
      function: {
        name: "browse_webpage",
        description:
          "在后台浏览器打开并抓取指定网址的 DOM 内容与链接（共享侧边栏登录态）。仅在用户指定了新网址且当前浏览器未打开该网址时使用。",
        parameters: {
          type: "object",
          properties: {
            url: {
              type: "string",
              description: "完整 http/https 网址。",
            },
            selector: {
              type: "string",
              description: "可选，CSS 选择器。",
            },
            waitMs: {
              type: "integer",
              description: "可选，加载后等待毫秒数，默认 1200。",
            },
          },
          required: ["url"],
        },
      },
    },
  ];

  const TOOL_LABELS = {
    read_current_browser: "读取当前页面 DOM",
    interact_current_browser: "操作当前网页",
    browse_webpage: "后台打开并抓取网页",
  };

  function scrollToBottom() {
    requestAnimationFrame(() => {
      if (scrollEl) scrollEl.scrollTop = scrollEl.scrollHeight;
    });
  }

  function buildSystemPrompt() {
    const browserHint = activeBrowserLabel
      ? `用户当前正在侧边栏浏览网页（视图标识：${activeBrowserLabel}）。涉及“当前页面/这个网页/这里”的提问或操作时，请直接调用 read_current_browser 或 interact_current_browser。`
      : "用户当前未打开内嵌浏览器；如用户要求抓取某个网址，请调用 browse_webpage（共享侧边栏登录态）。";
    const entryHint = selectedEntry
      ? `\n用户当前还选中了本地订阅文章：《${selectedEntry.title}》（${selectedEntry.url || ""}）。`
      : "";
    return `你是“暮读”AI 网页助手。${browserHint}${entryHint}\n拿到网页内容后直接用清晰简洁的中文整理回复用户。`;
  }

  async function executeDockTool(name, rawArgs) {
    let args = {};
    try {
      args = rawArgs ? JSON.parse(rawArgs) : {};
    } catch {}

    if (!desktop) return { error: "网页 DOM 操作仅在桌面端可用" };

    if (name === "read_current_browser") {
      if (!activeBrowserLabel) {
        return { error: "当前没有正在浏览的网页，如需打开新网页请调用 browse_webpage" };
      }
      return await command("ai_dom_read_active", {
        targetLabel: activeBrowserLabel,
        selector: typeof args.selector === "string" && args.selector.trim() ? args.selector.trim() : null,
        extractMode: typeof args.extractMode === "string" ? args.extractMode : null,
      });
    }

    if (name === "interact_current_browser") {
      const action = String(args.action || "").trim();
      if (!action) return { error: "缺少 action" };
      return await command("ai_dom_interact", {
        targetLabel: activeBrowserLabel || null,
        action,
        selector: typeof args.selector === "string" && args.selector.trim() ? args.selector.trim() : null,
        value: args.value != null ? String(args.value) : null,
        extractSelector:
          typeof args.extractSelector === "string" && args.extractSelector.trim()
            ? args.extractSelector.trim()
            : null,
        waitMs: typeof args.waitMs === "number" ? args.waitMs : null,
      });
    }

    if (name === "browse_webpage") {
      const url = String(args.url || "").trim();
      if (!url) return { error: "缺少 url" };
      return await command("ai_dom_fetch", {
        url,
        selector: typeof args.selector === "string" && args.selector.trim() ? args.selector.trim() : null,
        waitMs: typeof args.waitMs === "number" ? args.waitMs : null,
        extractMode: null,
      });
    }

    return { error: `未知工具：${name}` };
  }

  function stopSending() {
    abortCtrl?.abort();
    abortCtrl = null;
    sending = false;
  }

  function handleSpotlightMove(event) {
    const card = event.currentTarget;
    if (!(card instanceof HTMLElement)) return;
    const rect = card.getBoundingClientRect();
    card.style.setProperty("--mx", `${event.clientX - rect.left}px`);
    card.style.setProperty("--my", `${event.clientY - rect.top}px`);
  }

  async function send(presetText = "") {
    const prompt = (presetText || inputText).trim();
    if (!prompt || sending) return;
    if (!config.model) {
      if (onopenconfig) {
        onopenconfig();
      } else {
        messages = [
          ...messages,
          {
            id: `a-${Date.now()}`,
            role: "assistant",
            content: "尚未配置 AI 模型，请先在主窗口右上角的“AI 模型配置”中设置后再使用。",
          },
        ];
      }
      return;
    }
    if (!presetText) inputText = "";

    const userMsg = { id: `u-${Date.now()}`, role: /** @type {const} */ ("user"), content: prompt };
    const assistantMsg = {
      id: `a-${Date.now() + 1}`,
      role: /** @type {const} */ ("assistant"),
      content: "",
      reasoning: "",
      toolSteps: [],
    };
    messages = [...messages, userMsg, assistantMsg];
    sending = true;
    scrollToBottom();

    const ctrl = new AbortController();
    abortCtrl = ctrl;

    const apiMessages = [
      { role: "system", content: buildSystemPrompt() },
      ...messages
        .slice(0, -1)
        .filter((m) => m.content.trim())
        .map((m) => ({ role: m.role, content: m.content })),
    ];

    try {
      for (let round = 0; round < 6; round++) {
        if (ctrl.signal.aborted) break;
        /** @type {any[]} */
        let pendingToolCalls = [];
        let roundText = "";

        await streamAiChat(
          {
            baseUrl: config.baseUrl,
            apiKey: config.apiKey,
            model: config.model,
            apiType: config.apiType,
          },
          apiMessages,
          (event) => {
            const idx = messages.length - 1;
            const cur = messages[idx];
            if (!cur) return;
            if (event.type === "reasoning") {
              cur.reasoning = (cur.reasoning || "") + (event.text || "");
              scrollToBottom();
            } else if (event.type === "delta") {
              const delta = event.text || "";
              roundText += delta;
              cur.content += delta;
              scrollToBottom();
            } else if (event.type === "tool_calls" && Array.isArray(event.toolCalls)) {
              pendingToolCalls = event.toolCalls;
            }
          },
          DOCK_TOOLS,
          ctrl.signal,
        );

        if (pendingToolCalls.length === 0 || ctrl.signal.aborted) {
          break;
        }

        apiMessages.push({
          role: "assistant",
          content: roundText || null,
          tool_calls: pendingToolCalls,
        });

        for (const call of pendingToolCalls) {
          const toolName = call?.function?.name || "unknown";
          const toolArgs = call?.function?.arguments || "";
          const cur = messages[messages.length - 1];
          let stepIdx = -1;
          if (cur) {
            cur.toolSteps = [...(cur.toolSteps || []), { name: toolName, status: "running" }];
            stepIdx = cur.toolSteps.length - 1;
          }
          scrollToBottom();

          let result;
          try {
            result = await executeDockTool(toolName, toolArgs);
            if (cur && stepIdx >= 0) cur.toolSteps[stepIdx].status = "done";
          } catch (err) {
            result = { error: errorMessage(err) };
            if (cur && stepIdx >= 0) cur.toolSteps[stepIdx].status = "error";
          }
          apiMessages.push({
            role: "tool",
            tool_call_id: call.id,
            content: JSON.stringify(result),
          });
        }
      }
    } catch (err) {
      if (!ctrl.signal.aborted) {
        const cur = messages[messages.length - 1];
        if (cur) cur.content += `\n\n> 请求失败：${errorMessage(err)}`;
      }
    } finally {
      sending = false;
      abortCtrl = null;
      scrollToBottom();
    }
  }

  function handleHeadMouseDown(event) {
    if (!floating || !desktop || event.button !== 0) return;
    if (event.target instanceof Element && event.target.closest("button, a, input, textarea")) {
      return;
    }
    getCurrentWindow().startDragging().catch(() => {});
  }
</script>

<aside class="ai-dock" class:floating aria-label="AI 悬浮助手">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <header class="dock-head" data-tauri-drag-region={floating ? "" : undefined} onmousedown={handleHeadMouseDown}>
    <div class="dock-title" data-tauri-drag-region={floating ? "" : undefined}>
      <span class="brand-name">AI 助手</span>
      {#if config.model || currentProvider?.name}
        <span class="model-pill" title={config.model || currentProvider?.name}>
          {config.model || currentProvider?.name}
        </span>
      {/if}
    </div>
    <div class="dock-actions">
      {#if messages.length > 0}
        <button class="dock-icon" title="清空对话" aria-label="清空对话" onclick={() => (messages = [])}>
          <Trash2 size={14} />
        </button>
      {/if}
      <button class="dock-icon" title="收起 AI 助手" aria-label="收起 AI 助手" onclick={() => onclose?.()}>
        <X size={15} />
      </button>
    </div>
  </header>

  <div class="dock-context-bar">
    <div class="context-pill" class:linked={Boolean(activeBrowserLabel)}>
      <span class="pulse-dot"></span>
      <Globe size={11} />
      <span>{contextLabel}</span>
    </div>
  </div>

  <div class="dock-messages" bind:this={scrollEl}>
    {#if messages.length === 0}
      <div class="dock-empty">
        <div class="empty-hero blur-in">
          <div class="hero-orb">
            <Bot size={22} strokeWidth={1.6} />
          </div>
          <h3>随时联动当前网页</h3>
          <p>直接读取、点击或整理当前浏览器内容，登录态自动同步</p>
        </div>

        <div class="spotlight-grid blur-in">
          {#each quickActions as item (item.title)}
            {@const Icon = item.icon}
            <button
              type="button"
              class="spotlight-card"
              onpointermove={handleSpotlightMove}
              onclick={() => {
                if (item.fillOnly) {
                  inputText = "帮我抓取 ";
                } else {
                  send(item.prompt);
                }
              }}
            >
              <span class="spot-icon"><Icon size={14} /></span>
              <span class="spot-body">
                <strong>{item.title}</strong>
                <small>{item.desc}</small>
              </span>
            </button>
          {/each}
        </div>
      </div>
    {:else}
      {#each messages as msg (msg.id)}
        <div class="dock-msg blur-in" class:is-user={msg.role === "user"}>
          {#if msg.role === "user"}
            <div class="user-bubble">{msg.content}</div>
          {:else}
            {#if msg.toolSteps && msg.toolSteps.length > 0}
              <div class="tool-pills">
                {#each msg.toolSteps as step, i (`${step.name}-${i}`)}
                  <span class="tool-pill" class:done={step.status === "done"} class:error={step.status === "error"}>
                    {#if step.status === "running"}
                      <LoaderCircle size={11} class="spin" />
                      <span class="shiny-text">{TOOL_LABELS[step.name] || step.name}…</span>
                    {:else if step.status === "done"}
                      <Check size={11} />
                      <span>{TOOL_LABELS[step.name] || step.name}</span>
                    {:else}
                      <Wrench size={11} />
                      <span>{TOOL_LABELS[step.name] || step.name}</span>
                    {/if}
                  </span>
                {/each}
              </div>
            {/if}
            {#if msg.reasoning}
              <details class="dock-reasoning">
                <summary>思考过程</summary>
                <pre>{msg.reasoning}</pre>
              </details>
            {/if}
            <div class="dock-md">
              {#if msg.content}
                {@html renderMarkdown(msg.content)}
              {:else if sending}
                <span class="shiny-text dock-thinking">正在思考并分析内容…</span>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    {/if}
  </div>

  <div class="composer-wrap">
    <form
      class="dock-composer"
      class:is-streaming={sending}
      onsubmit={(e) => {
        e.preventDefault();
        send();
      }}
    >
      <textarea
        rows="2"
        placeholder={activeBrowserLabel ? "问点什么，或让我点击/抓取当前网页…" : "输入问题或贴入要抓取的网址…"}
        bind:value={inputText}
        onkeydown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            send();
          }
        }}
      ></textarea>
      <div class="composer-actions">
        {#if sending}
          <button type="button" class="send-btn stop" title="停止生成" aria-label="停止生成" onclick={stopSending}>
            <Square size={12} />
          </button>
        {:else}
          <button type="submit" class="send-btn" title="发送 · Enter" aria-label="发送" disabled={!inputText.trim()}>
            <ArrowUp size={15} />
          </button>
        {/if}
      </div>
    </form>
  </div>
</aside>

<style>
  .ai-dock {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-width: 0;
    min-height: 0;
    background: var(--background);
    color: var(--foreground);
  }
  .ai-dock.floating {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 1px solid color-mix(in srgb, var(--foreground) 12%, transparent);
    border-radius: 12px;
    box-shadow: inset 0 1px 0 color-mix(in srgb, #ffffff 8%, transparent);
    overflow: hidden;
  }
  .ai-dock.floating .dock-head {
    cursor: grab;
    user-select: none;
  }
  .ai-dock.floating .dock-head:active {
    cursor: grabbing;
  }

  .dock-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 44px;
    padding: 0 12px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    background: color-mix(in srgb, var(--surface-low) 70%, var(--background));
    flex-shrink: 0;
  }
  .dock-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
  }
  .brand-name {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 0.01em;
    flex-shrink: 0;
  }
  .model-pill {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 11px;
    color: var(--muted-foreground);
    background: color-mix(in srgb, var(--accent) 75%, transparent);
    border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dock-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }
  .dock-icon {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 7px;
    color: var(--muted-foreground);
    transition: background-color 0.14s, color 0.14s;
  }
  .dock-icon:hover {
    background: var(--accent);
    color: var(--foreground);
  }

  .dock-context-bar {
    padding: 7px 12px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 65%, transparent);
    background: color-mix(in srgb, var(--surface-low) 45%, transparent);
    flex-shrink: 0;
  }
  .context-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 11.5px;
    color: var(--muted-foreground);
    background: color-mix(in srgb, var(--card) 85%, transparent);
    border: 1px solid color-mix(in srgb, var(--border) 75%, transparent);
  }
  .context-pill span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pulse-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--muted-foreground);
    flex-shrink: 0;
  }
  .context-pill.linked {
    color: #45b989;
    border-color: color-mix(in srgb, #45b989 30%, transparent);
    background: color-mix(in srgb, #45b989 8%, var(--card));
  }
  .context-pill.linked .pulse-dot {
    background: #45b989;
    box-shadow: 0 0 0 0 rgba(69, 185, 137, 0.55);
    animation: pulseGlow 2.2s infinite;
  }
  @keyframes pulseGlow {
    0% {
      box-shadow: 0 0 0 0 rgba(69, 185, 137, 0.55);
    }
    70% {
      box-shadow: 0 0 0 5px rgba(69, 185, 137, 0);
    }
    100% {
      box-shadow: 0 0 0 0 rgba(69, 185, 137, 0);
    }
  }

  .dock-messages {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 12px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    scrollbar-width: none;
    -ms-overflow-style: none;
  }
  .dock-messages::-webkit-scrollbar,
  .dock-reasoning pre::-webkit-scrollbar {
    width: 0 !important;
    height: 0 !important;
    display: none !important;
  }

  .dock-empty {
    margin: auto 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 8px 4px;
  }
  .empty-hero {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
  }
  .hero-orb {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border-radius: 12px;
    background: radial-gradient(circle at 30% 30%, rgba(79, 70, 229, 0.22), rgba(16, 185, 129, 0.12));
    border: 1px solid color-mix(in srgb, var(--foreground) 12%, transparent);
    color: var(--foreground);
    margin-bottom: 4px;
  }
  .empty-hero h3 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 600;
    color: var(--foreground);
  }
  .empty-hero p {
    margin: 0;
    font-size: 12px;
    line-height: 1.55;
    color: var(--muted-foreground);
    max-width: 280px;
  }

  .spotlight-grid {
    display: grid;
    gap: 8px;
  }
  .spotlight-card {
    --mx: 50%;
    --my: 50%;
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 10px 12px;
    text-align: left;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, var(--border) 85%, transparent);
    background: color-mix(in srgb, var(--card) 92%, transparent);
    overflow: hidden;
    transition: border-color 0.18s ease, transform 0.15s ease;
  }
  .spotlight-card::before {
    content: "";
    position: absolute;
    inset: 0;
    background: radial-gradient(
      180px circle at var(--mx) var(--my),
      color-mix(in srgb, var(--hub-accent) 16%, transparent),
      transparent 70%
    );
    opacity: 0;
    transition: opacity 0.2s ease;
    pointer-events: none;
  }
  .spotlight-card:hover {
    border-color: color-mix(in srgb, var(--hub-accent) 55%, var(--border));
    transform: translateY(-1px);
  }
  .spotlight-card:hover::before {
    opacity: 1;
  }
  .spot-icon {
    position: relative;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent) 85%, transparent);
    color: var(--foreground);
    flex-shrink: 0;
  }
  .spot-body {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .spot-body strong {
    font-size: 12.5px;
    font-weight: 500;
    color: var(--foreground);
  }
  .spot-body small {
    font-size: 11.5px;
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .blur-in {
    animation: blurIn 0.22s cubic-bezier(0.2, 0, 0, 1) both;
  }
  @keyframes blurIn {
    from {
      opacity: 0;
      filter: blur(4px);
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      filter: blur(0);
      transform: translateY(0);
    }
  }

  .shiny-text {
    display: inline-block;
    background: linear-gradient(
      115deg,
      var(--muted-foreground) 35%,
      var(--foreground) 50%,
      var(--muted-foreground) 65%
    );
    background-size: 220% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    animation: shineText 1.8s linear infinite;
  }
  @keyframes shineText {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: -100% 0;
    }
  }

  .dock-msg.is-user {
    display: flex;
    justify-content: flex-end;
  }
  .user-bubble {
    max-width: 86%;
    padding: 8px 12px;
    border-radius: 12px 12px 4px 12px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--accent) 95%, #4f46e5), var(--accent));
    border: 1px solid color-mix(in srgb, var(--foreground) 8%, transparent);
    color: var(--foreground);
    font-size: 13px;
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .tool-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-bottom: 7px;
  }
  .tool-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: 999px;
    font-size: 11px;
    border: 1px solid color-mix(in srgb, var(--border) 85%, transparent);
    color: var(--muted-foreground);
    background: var(--card);
  }
  .tool-pill.done {
    color: #45b989;
    border-color: color-mix(in srgb, #45b989 28%, transparent);
    background: color-mix(in srgb, #45b989 7%, var(--card));
  }
  .tool-pill.error {
    color: var(--destructive);
    border-color: color-mix(in srgb, var(--destructive) 30%, transparent);
  }
  .dock-reasoning {
    margin-bottom: 6px;
    padding: 6px 9px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--surface-low) 75%, transparent);
    border: 1px solid color-mix(in srgb, var(--border) 65%, transparent);
    font-size: 11.5px;
    color: var(--muted-foreground);
  }
  .dock-reasoning summary {
    cursor: pointer;
    user-select: none;
  }
  .dock-reasoning pre {
    margin: 5px 0 0;
    white-space: pre-wrap;
    font-family: inherit;
    max-height: 150px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .dock-md {
    font-size: 13px;
    line-height: 1.65;
    color: var(--foreground);
    word-break: break-word;
  }
  .dock-md :global(p) {
    margin: 0 0 8px;
  }
  .dock-md :global(p:last-child) {
    margin-bottom: 0;
  }
  .dock-md :global(a) {
    color: #45b989;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .dock-md :global(code) {
    padding: 1px 5px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--accent) 85%, transparent);
    font-size: 12px;
  }
  .dock-md :global(pre) {
    margin: 8px 0;
    padding: 9px 11px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--surface-low) 90%, #000);
    border: 1px solid var(--border);
    overflow-x: auto;
    font-size: 12px;
  }
  .dock-md :global(ul),
  .dock-md :global(ol) {
    margin: 4px 0 8px;
    padding-left: 18px;
  }
  .dock-thinking {
    font-size: 12.5px;
  }

  .composer-wrap {
    padding: 8px 12px 12px;
    background: linear-gradient(to top, var(--background) 80%, transparent);
    flex-shrink: 0;
  }
  .dock-composer {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding: 8px 8px 8px 12px;
    border-radius: 14px;
    border: 1px solid color-mix(in srgb, var(--border) 90%, transparent);
    background: color-mix(in srgb, var(--card) 94%, transparent);
    box-shadow: 0 4px 16px -6px rgba(0, 0, 0, 0.25);
    transition: border-color 0.18s ease, box-shadow 0.18s ease;
  }
  .dock-composer:focus-within {
    border-color: color-mix(in srgb, #45b989 60%, var(--hub-accent));
    box-shadow: 0 0 0 2px color-mix(in srgb, #45b989 15%, transparent);
  }
  .dock-composer.is-streaming {
    border-color: color-mix(in srgb, #4f46e5 55%, #45b989);
    box-shadow: 0 0 0 2px color-mix(in srgb, #4f46e5 16%, transparent);
  }
  .dock-composer textarea {
    flex: 1;
    min-width: 0;
    resize: none;
    border: 0;
    padding: 2px 0;
    font: inherit;
    font-size: 13px;
    line-height: 1.45;
    background: transparent;
    color: var(--foreground);
    outline: none;
  }
  .composer-actions {
    display: flex;
    align-items: center;
    flex-shrink: 0;
  }
  .send-btn {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 9px;
    background: var(--foreground);
    color: var(--background);
    transition: transform 0.12s ease, opacity 0.15s ease;
  }
  .send-btn:hover:not(:disabled) {
    transform: scale(1.05);
  }
  .send-btn:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .send-btn.stop {
    background: var(--destructive);
    color: #fff;
  }
</style>
