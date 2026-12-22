<script>
  import {
    Activity,
    CheckCircle2,
    ChevronDown,
    ChevronRight,
    Database,
    Download,
    Eye,
    EyeOff,
    LoaderCircle,
    Moon,
    Palette,
    Plus,
    RefreshCw,
    Sparkles,
    Sun,
    Trash2,
    Upload,
    X,
    Zap,
  } from "lucide-svelte";
  import { errorMessage, fetchAiModels, getSourceHealth, probeAiConnection } from "../api.js";
  import {
    AI_PRESETS,
    AI_PROTOCOLS,
    createProvider,
    getActiveProvider,
    loadAiStore,
  } from "../ai-config.js";
  import Button from "./ui/Button.svelte";

  let {
    open = false,
    busy = false,
    desktop = false,
    appInfo = null,
    themeDark = false,
    ontoggletheme,
    aiStore = $bindable(loadAiStore()),
    initialTab = "ai",
    onclose,
    onimport,
    onexport,
    onbackup,
    oncleanup,
  } = $props();

  const NAV_ITEMS = [
    { id: "ai", label: "模型与供应商", icon: Sparkles },
    { id: "appearance", label: "外观", icon: Palette },
    { id: "health", label: "源健康度审计", icon: Activity },
    { id: "data", label: "数据与备份", icon: Database },
  ];

  let activeTab = $state("ai");
  let showKey = $state(false);
  let newModelInput = $state("");
  let modelFilter = $state("");
  let loadingModels = $state(false);
  let probing = $state(false);
  let feedback = $state("");
  let feedbackError = $state("");
  let healthRows = $state(/** @type {any[]} */ ([]));
  let healthLoading = $state(false);
  let healthError = $state("");

  async function loadSourceHealth() {
    if (!desktop) return;
    healthLoading = true;
    healthError = "";
    try {
      healthRows = (await getSourceHealth()) || [];
    } catch (err) {
      healthError = errorMessage(err);
    } finally {
      healthLoading = false;
    }
  }

  /** @type {"edit" | "new" | null} */
  let editorMode = $state(null);
  let draft = $state(createProvider());

  let currentProvider = $derived(getActiveProvider(aiStore));

  let filteredSavedModels = $derived(
    draft.models.filter((id) => {
      const q = modelFilter.trim().toLowerCase();
      return !q || id.toLowerCase().includes(q);
    }),
  );

  $effect(() => {
    if (open) {
      activeTab = initialTab === "data" || initialTab === "appearance" || initialTab === "health" ? initialTab : "ai";
      editorMode = null;
      feedback = "";
      feedbackError = "";
    }
  });

  $effect(() => {
    if (open && activeTab === "health" && desktop) {
      loadSourceHealth();
    }
  });

  function hostOf(url) {
    try {
      return new URL(url).host;
    } catch {
      return url || "未配置地址";
    }
  }

  function maskKey(key) {
    const clean = (key || "").trim();
    if (!clean) return "本地无密钥";
    if (clean.length <= 8) return "••••••";
    return `${clean.slice(0, 4)}...${clean.slice(-4)}`;
  }

  function protocolLabel(id) {
    return AI_PROTOCOLS.find((p) => p.id === id)?.label || id;
  }

  function activateProvider(id) {
    aiStore.activeProviderId = id;
    feedback = "";
    feedbackError = "";
  }

  function openEditProvider(provider) {
    draft = createProvider({ ...provider, models: [...provider.models] });
    editorMode = "edit";
    modelFilter = "";
    showKey = false;
    feedback = "";
    feedbackError = "";
  }

  function openNewProvider() {
    draft = createProvider({
      id: "",
      name: "",
      apiType: "openai",
      baseUrl: "https://api.openai.com/v1",
      apiKey: "",
      activeModel: "gpt-4o-mini",
      models: ["gpt-4o-mini"],
      systemPrompt: "",
    });
    editorMode = "new";
    modelFilter = "";
    showKey = false;
    feedback = "";
    feedbackError = "";
  }

  function cancelEditor() {
    editorMode = null;
    feedback = "";
    feedbackError = "";
  }

  function saveDraft() {
    const cleanName = draft.name.trim() || hostOf(draft.baseUrl) || "未命名供应商";
    const cleanUrl = draft.baseUrl.trim().replace(/\/+$/, "");
    if (!cleanUrl) {
      feedbackError = "请填写 Base URL";
      return;
    }
    const saved = createProvider({
      ...draft,
      name: cleanName,
      baseUrl: cleanUrl,
      apiKey: draft.apiKey.trim(),
      activeModel: draft.activeModel.trim() || draft.models[0] || "gpt-4o-mini",
      models: draft.models,
    });

    if (editorMode === "new") {
      aiStore.providers = [...aiStore.providers, saved];
      aiStore.activeProviderId = saved.id;
      feedback = `已新增并启用供应商「${saved.name}」`;
    } else {
      aiStore.providers = aiStore.providers.map((p) => (p.id === saved.id ? saved : p));
      feedback = `已保存「${saved.name}」的配置`;
    }
    feedbackError = "";
    editorMode = null;
  }

  function deleteProviderById(id) {
    if (aiStore.providers.length <= 1) return;
    const removed = aiStore.providers.find((p) => p.id === id);
    const remaining = aiStore.providers.filter((p) => p.id !== id);
    aiStore.providers = remaining;
    if (aiStore.activeProviderId === id) {
      aiStore.activeProviderId = remaining[0].id;
    }
    if (editorMode === "edit" && draft.id === id) {
      editorMode = null;
    }
    feedback = `已删除「${removed?.name || "供应商"}」`;
    feedbackError = "";
  }

  function selectProtocol(protocol) {
    const isDefaultBase =
      !draft.baseUrl.trim() ||
      AI_PROTOCOLS.some((item) => item.baseUrl === draft.baseUrl.trim().replace(/\/$/, ""));
    draft.apiType = protocol.id;
    if (isDefaultBase) {
      draft.baseUrl = protocol.baseUrl;
    }
    feedback = "";
    feedbackError = "";
  }

  function applyPresetToDraft(preset) {
    if (!draft.name.trim()) {
      draft.name = preset.label;
    }
    draft.apiType = preset.apiType;
    draft.baseUrl = preset.baseUrl;
    draft.activeModel = preset.model;
    draft.models = [...new Set([...preset.models, ...draft.models])];
    feedback = `已套用「${preset.label}」预设，请填好密钥后点击下方「保存」`;
    feedbackError = "";
  }

  function addSavedModel(modelName) {
    const clean = (modelName ?? newModelInput).trim();
    if (!clean) return;
    if (!draft.models.includes(clean)) {
      draft.models = [...draft.models, clean];
    }
    draft.activeModel = clean;
    if (modelName === undefined) {
      newModelInput = "";
    }
  }

  function removeSavedModel(modelId) {
    if (draft.models.length <= 1) return;
    draft.models = draft.models.filter((m) => m !== modelId);
    if (draft.activeModel === modelId) {
      draft.activeModel = draft.models[0];
    }
  }

  function keepOnlyActiveModel() {
    const active = draft.activeModel.trim() || draft.models[0];
    if (!active) return;
    draft.models = [active];
    draft.activeModel = active;
    modelFilter = "";
    feedback = `已精简，仅保留当前模型 ${active}`;
    feedbackError = "";
  }

  function buildRuntimeConfig() {
    return {
      baseUrl: draft.baseUrl.trim(),
      apiKey: draft.apiKey.trim(),
      model: draft.activeModel.trim(),
      apiType: draft.apiType,
    };
  }

  async function fetchModels() {
    if (loadingModels) return;
    loadingModels = true;
    feedback = "正在获取模型列表…";
    feedbackError = "";
    try {
      const list = await fetchAiModels(buildRuntimeConfig());
      const ids = [...new Set((Array.isArray(list) ? list : []).map((m) => m.id).filter(Boolean))];
      if (ids.length === 0) {
        feedback = "";
        feedbackError = "接口返回成功，但没有可用模型。";
        return;
      }
      draft.models = [...new Set([...ids, ...draft.models])];
      if (!draft.activeModel.trim() || !draft.models.includes(draft.activeModel)) {
        draft.activeModel = ids[0];
      }
      feedback = `已拉取全部 ${ids.length} 个模型（当前草稿共 ${draft.models.length} 个），别忘了点底部「保存」。`;
    } catch (err) {
      feedback = "";
      feedbackError = errorMessage(err);
    } finally {
      loadingModels = false;
    }
  }

  async function probeConnection() {
    if (probing) return;
    const cfg = buildRuntimeConfig();
    if (!cfg.model) {
      feedbackError = "请先填写或选择一个模型名称。";
      return;
    }
    probing = true;
    feedback = `正在测试 ${cfg.model} 的连接…`;
    feedbackError = "";
    const started = performance.now();
    try {
      const reply = await probeAiConnection(cfg);
      const ms = Math.round(performance.now() - started);
      feedback = `${cfg.model} 连接成功（${ms} ms）${reply ? ` · 返回：${reply.slice(0, 24)}` : ""}`;
    } catch (err) {
      feedback = "";
      feedbackError = errorMessage(err);
    } finally {
      probing = false;
    }
  }
</script>

{#if open}
  <div class="settings-fullscreen" role="dialog" aria-modal="true" aria-label="设置">
    <aside class="settings-nav" aria-label="设置分类">
      <div class="settings-nav-title">设置</div>
      <nav class="settings-nav-list">
        {#each NAV_ITEMS as item (item.id)}
          <button
            type="button"
            class="settings-nav-item"
            class:active={activeTab === item.id}
            aria-current={activeTab === item.id ? "page" : undefined}
            onclick={() => (activeTab = item.id)}
          >
            <item.icon size={15} />
            <span>{item.label}</span>
          </button>
        {/each}
      </nav>
      <div class="settings-nav-footer">
        <span>快捷键 · Esc 关闭</span>
        <span>v{appInfo?.version || "0.1.0"}</span>
      </div>
    </aside>

    <main class="settings-main">
      <header class="settings-main-header">
        <h2>{NAV_ITEMS.find((i) => i.id === activeTab)?.label}</h2>
        <Button variant="ghost" size="sm" aria-label="关闭设置" onclick={() => onclose?.()}>
          <X size={15} /><span>关闭</span>
        </Button>
      </header>

      <div class="settings-main-body">
        {#key activeTab}
          <div class="settings-pane">
            {#if activeTab === "ai"}
              <p class="pane-desc">
                管理多个大模型供应商与常用模型列表，支持在「AI 总结」页一键切换，所有配置仅保存在本机。
              </p>

              <div class="settings-group">
                <div class="group-header">
                  <h3>已保存供应商（{aiStore.providers.length}）</h3>
                  <div class="group-actions">
                    <Button variant="outline" size="sm" onclick={openNewProvider}>
                      <Plus size={13} /><span>新增供应商</span>
                    </Button>
                  </div>
                </div>

                <div class="provider-rows" role="list" aria-label="已保存供应商">
                  {#each aiStore.providers as item (item.id)}
                    {@const isActive = item.id === currentProvider.id}
                    {@const isEditing = editorMode === "edit" && draft.id === item.id}
                    <div class="provider-row" class:active={isActive} class:editing={isEditing} role="listitem">
                      <button
                        type="button"
                        class="provider-row-main"
                        onclick={() => openEditProvider(item)}
                      >
                        <div class="provider-row-title">
                          <strong>{item.name || "未命名"}</strong>
                          <span class="proto-badge">{protocolLabel(item.apiType)}</span>
                        </div>
                        <div class="provider-row-meta">
                          {hostOf(item.baseUrl)} · {item.models.length} 个模型 · 当前 {item.activeModel}
                        </div>
                      </button>

                      <div class="provider-row-right">
                        <span class="key-status">
                          <span class="status-dot" class:on={isActive}></span>
                          <span>{maskKey(item.apiKey)}</span>
                        </span>

                        <button
                          type="button"
                          role="switch"
                          aria-checked={isActive}
                          aria-label={`启用 ${item.name}`}
                          class="switch-pill"
                          class:on={isActive}
                          onclick={() => activateProvider(item.id)}
                        >
                          <span class="switch-thumb"></span>
                        </button>

                        <button
                          type="button"
                          class="row-arrow"
                          title="编辑该供应商"
                          aria-label={`编辑 ${item.name}`}
                          onclick={() => openEditProvider(item)}
                        >
                          <ChevronRight size={15} />
                        </button>
                      </div>
                    </div>
                  {/each}
                </div>

                {#if !editorMode && feedback}
                  <p class="status-msg ok" role="status">{feedback}</p>
                {/if}
                {#if !editorMode && feedbackError}
                  <p class="status-msg err" role="alert">{feedbackError}</p>
                {/if}
              </div>

              {#if editorMode}
                <div class="settings-group">
                  <div class="group-header">
                    <h3>{editorMode === "new" ? "新增供应商" : `编辑供应商 · ${draft.name || "未命名"}`}</h3>
                    {#if editorMode === "edit" && aiStore.providers.length > 1}
                      <Button
                        variant="ghost"
                        size="sm"
                        onclick={() => deleteProviderById(draft.id)}
                        title="删除该供应商"
                      >
                        <Trash2 size={13} /><span>删除</span>
                      </Button>
                    {/if}
                  </div>
                  <div class="settings-card">
                    <div class="preset-row">
                      <span class="row-label">套用预设</span>
                      <div class="preset-chips">
                        {#each AI_PRESETS as preset (preset.label)}
                          <button
                            type="button"
                            class="chip"
                            onclick={() => applyPresetToDraft(preset)}
                          >
                            {preset.label}
                          </button>
                        {/each}
                      </div>
                    </div>

                    <div class="ai-form">
                      <label class="field">
                        <span class="field-label">供应商名称</span>
                        <input
                          type="text"
                          bind:value={draft.name}
                          placeholder="例如 小羊毛公益站、DeepSeek、本地 Ollama"
                        />
                      </label>

                      <div class="field">
                        <span class="field-label">接口协议</span>
                        <div class="protocol-tabs" role="group" aria-label="接口协议">
                          {#each AI_PROTOCOLS as p (p.id)}
                            <button
                              type="button"
                              aria-pressed={draft.apiType === p.id}
                              class:active={draft.apiType === p.id}
                              onclick={() => selectProtocol(p)}
                            >
                              {p.label}
                            </button>
                          {/each}
                        </div>
                      </div>

                      <label class="field">
                        <span class="field-label">Base URL</span>
                        <input
                          type="url"
                          bind:value={draft.baseUrl}
                          placeholder="https://api.openai.com/v1"
                          autocomplete="url"
                        />
                      </label>

                      <label class="field">
                        <span class="field-label">API Key <small>本地模型可留空</small></span>
                        <div class="inline-row">
                          <input
                            type={showKey ? "text" : "password"}
                            bind:value={draft.apiKey}
                            placeholder="sk-..."
                            autocomplete="off"
                            spellcheck="false"
                          />
                          <Button
                            variant="outline"
                            size="sm"
                            onclick={() => (showKey = !showKey)}
                            title={showKey ? "隐藏密钥" : "显示密钥"}
                          >
                            {#if showKey}<EyeOff size={13} />{:else}<Eye size={13} />{/if}
                            <span>{showKey ? "隐藏" : "显示"}</span>
                          </Button>
                        </div>
                      </label>

                      <div class="field">
                        <div class="models-header">
                          <span class="field-label">
                            已保存模型（共 {draft.models.length} 个）
                            <small>点击标签即可设为默认模型</small>
                          </span>
                          {#if draft.models.length > 1}
                            <button
                              type="button"
                              class="clear-models-btn"
                              onclick={keepOnlyActiveModel}
                              title="只保留当前选中的模型"
                            >
                              仅保留当前
                            </button>
                          {/if}
                        </div>

                        {#if draft.models.length > 6}
                          <input
                            type="text"
                            class="filter-saved-input"
                            bind:value={modelFilter}
                            placeholder={`搜索 ${draft.models.length} 个模型…`}
                            aria-label="搜索已保存模型"
                          />
                        {/if}

                        <div class="saved-models">
                          {#each filteredSavedModels as modelId (modelId)}
                            <div class="model-tag" class:active={draft.activeModel === modelId}>
                              <button
                                type="button"
                                class="model-tag-select"
                                onclick={() => {
                                  draft.activeModel = modelId;
                                  feedback = `已设为默认模型：${modelId}`;
                                  feedbackError = "";
                                }}
                              >
                                {modelId}
                              </button>
                              {#if draft.models.length > 1}
                                <button
                                  type="button"
                                  class="model-tag-remove"
                                  title="移除该模型"
                                  aria-label={`移除 ${modelId}`}
                                  onclick={() => removeSavedModel(modelId)}
                                >
                                  <X size={11} />
                                </button>
                              {/if}
                            </div>
                          {:else}
                            <div class="model-empty">没有匹配的模型</div>
                          {/each}
                        </div>

                        <div class="inline-row">
                          <input
                            type="text"
                            bind:value={newModelInput}
                            placeholder="输入模型 ID 后点添加，如 deepseek-reasoner"
                            onkeydown={(e) => {
                              if (e.key === "Enter") {
                                e.preventDefault();
                                addSavedModel();
                              }
                            }}
                          />
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={!newModelInput.trim()}
                            onclick={() => addSavedModel()}
                          >
                            <Plus size={13} /><span>添加</span>
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={loadingModels || probing}
                            onclick={fetchModels}
                          >
                            {#if loadingModels}<LoaderCircle size={13} class="spin" />{/if}
                            <span>获取全部模型</span>
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            disabled={loadingModels || probing}
                            onclick={probeConnection}
                          >
                            {#if probing}<LoaderCircle size={13} class="spin" />{:else}<Zap size={13} />{/if}
                            <span>测试连接</span>
                          </Button>
                        </div>
                      </div>

                      <details class="advanced-box">
                        <summary>
                          <span>高级设置（系统提示词）</span>
                          <ChevronDown size={14} />
                        </summary>
                        <div class="advanced-body">
                          <label class="field">
                            <span class="field-label">自定义系统提示词 <small>留空使用默认阅读助手提示词</small></span>
                            <textarea
                              rows="3"
                              bind:value={draft.systemPrompt}
                              placeholder="例如：请始终用条目式总结，重点突出工程架构与可落地的技术细节。"
                            ></textarea>
                          </label>
                        </div>
                      </details>
                    </div>

                    {#if feedback}
                      <p class="status-msg ok" role="status">{feedback}</p>
                    {/if}
                    {#if feedbackError}
                      <p class="status-msg err" role="alert">{feedbackError}</p>
                    {/if}

                    <div class="editor-footer">
                      <Button variant="ghost" size="sm" onclick={cancelEditor}>取消</Button>
                      <Button variant="default" size="sm" onclick={saveDraft}>
                        <CheckCircle2 size={13} /><span>{editorMode === "new" ? "保存新供应商" : "保存配置"}</span>
                      </Button>
                    </div>
                  </div>
                </div>
              {/if}
            {:else if activeTab === "appearance"}
              <p class="pane-desc">配置桌面端色彩主题与界面显示方式。</p>
              <div class="settings-group">
                <h3>主题模式</h3>
                <div class="settings-card">
                  <div class="card-row">
                    <div class="card-info">
                      <strong>色彩外观</strong>
                      <span>选择浅色灰白或深色炭灰界面</span>
                    </div>
                    <div class="theme-segmented" role="group" aria-label="深浅色模式">
                      <button
                        type="button"
                        aria-pressed={!themeDark}
                        class:active={!themeDark}
                        onclick={() => themeDark && ontoggletheme?.()}
                      >
                        <Sun size={13} /><span>浅色</span>
                      </button>
                      <button
                        type="button"
                        aria-pressed={themeDark}
                        class:active={themeDark}
                        onclick={() => !themeDark && ontoggletheme?.()}
                      >
                        <Moon size={13} /><span>深色</span>
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            {:else if activeTab === "data"}
              <p class="pane-desc">导入导出 OPML 订阅源，或创建本地 SQLite 数据库完整备份。</p>
              <div class="settings-group">
                <h3>订阅列表</h3>
                <div class="settings-card">
                  <div class="card-row">
                    <div class="card-info">
                      <strong>OPML 互通</strong>
                      <span>与其他 RSS 阅读器导入或导出订阅列表</span>
                    </div>
                    <div class="actions">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!desktop || busy}
                        onclick={() => onimport?.()}
                      >
                        <Upload size={13} />导入 OPML
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={!desktop || busy}
                        onclick={() => onexport?.()}
                      >
                        <Download size={13} />导出 OPML
                      </Button>
                    </div>
                  </div>
                </div>
              </div>

              <div class="settings-group">
                <h3>本地资料库</h3>
                <div class="settings-card">
                  <div class="card-row">
                    <div class="card-info">
                      <strong>数据库备份</strong>
                      <span>保存所有订阅、抓取内容与阅读状态</span>
                    </div>
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={!desktop || busy}
                      onclick={() => onbackup?.()}
                    >
                      <Database size={13} />{busy ? "正在处理" : "创建备份"}
                    </Button>
                  </div>
                  <div class="card-row">
                    <div class="card-info">
                      <strong>清理与压缩数据库</strong>
                      <span>清理孤立阅读状态、合并全文索引并回收空闲空间</span>
                    </div>
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={!desktop || busy}
                      onclick={() => oncleanup?.()}
                    >
                      <Trash2 size={13} />{busy ? "正在处理" : "立即清理"}
                    </Button>
                  </div>
                  {#if appInfo}<p class="data-path">{appInfo.dataDir}</p>{/if}
                </div>
              </div>
            {:else if activeTab === "health"}
              <div class="settings-group">
                <div class="health-head">
                  <div>
                    <h3>近 30 天馆藏审计与源健康度</h3>
                    <p class="health-sub">统计各订阅源的更新量、跨源去重独有率、打开率与抓取异常，方便剔除失效或高重复噪音源。</p>
                  </div>
                  <Button variant="outline" size="sm" disabled={!desktop || healthLoading} onclick={loadSourceHealth}>
                    {#if healthLoading}<LoaderCircle size={13} class="spin" />{:else}<RefreshCw size={13} />{/if}
                    <span>刷新</span>
                  </Button>
                </div>
                {#if !desktop}
                  <div class="settings-card"><div class="card-row"><span class="card-info"><span>源健康度审计仅在桌面端可用。</span></span></div></div>
                {:else if healthError}
                  <p class="status-msg err" role="alert">{healthError}</p>
                {:else if healthRows.length === 0 && !healthLoading}
                  <div class="settings-card"><div class="card-row"><span class="card-info"><span>暂无订阅源数据。</span></span></div></div>
                {:else}
                  <div class="health-table-wrap">
                    <table class="health-table">
                      <thead>
                        <tr>
                          <th>订阅源</th>
                          <th>状态</th>
                          <th>30天新增</th>
                          <th>独有率</th>
                          <th>打开率</th>
                          <th>收藏</th>
                          <th>失败</th>
                        </tr>
                      </thead>
                      <tbody>
                        {#each healthRows as row (row.id)}
                          <tr>
                            <td class="health-title">
                              <strong>{row.title}</strong>
                              <span>{row.kind}{row.folder ? ` · ${row.folder}` : ""}</span>
                              {#if row.lastError}
                                <small class="health-err">{row.lastError}</small>
                              {/if}
                            </td>
                            <td>
                              <span class={`health-badge ${row.status}`}>
                                {row.status === "warning" ? "异常" : row.status === "stale" ? "停更" : row.status === "noisy" ? "高重复" : "健康"}
                              </span>
                            </td>
                            <td>{row.recentCount}</td>
                            <td>{Math.round((row.uniqueRatio || 0) * 100)}%</td>
                            <td>{Math.round((row.openRate || 0) * 100)}%</td>
                            <td>{row.starredCount}</td>
                            <td>{row.failures}</td>
                          </tr>
                        {/each}
                      </tbody>
                    </table>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        {/key}
      </div>
    </main>
  </div>
{/if}

<style>
  .health-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }
  .health-head h3 {
    margin: 0 0 4px;
  }
  .health-sub {
    margin: 0;
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
  .health-table-wrap {
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: auto;
    background: var(--card);
  }
  .health-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12.5px;
  }
  .health-table th,
  .health-table td {
    padding: 9px 10px;
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }
  .health-table th {
    font-size: 11.5px;
    color: var(--muted-foreground);
    font-weight: 600;
  }
  .health-table tbody tr:last-child td {
    border-bottom: none;
  }
  .health-title {
    white-space: normal !important;
    min-width: 190px;
  }
  .health-title strong {
    display: block;
    font-weight: 600;
    color: var(--foreground);
  }
  .health-title span {
    display: block;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .health-err {
    display: block;
    margin-top: 2px;
    font-size: 11px;
    color: #ef4444;
    word-break: break-word;
  }
  .health-badge {
    display: inline-block;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
  }
  .health-badge.healthy {
    background: rgba(69, 185, 137, 0.16);
    color: #45b989;
  }
  .health-badge.warning {
    background: rgba(239, 68, 68, 0.16);
    color: #f87171;
  }
  .health-badge.stale {
    background: rgba(148, 163, 184, 0.16);
    color: var(--muted-foreground);
  }
  .health-badge.noisy {
    background: rgba(245, 158, 11, 0.18);
    color: #fbbf24;
  }
  .settings-fullscreen {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    grid-template-columns: 224px minmax(0, 1fr);
    background: var(--background);
    animation: settingsFade var(--motion-duration-enter) var(--motion-ease);
  }
  @keyframes settingsFade {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .settings-nav {
    display: flex;
    flex-direction: column;
    padding: 24px 14px 18px;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
  }
  .settings-nav-title {
    padding: 0 12px 18px;
    font-size: 16px;
    font-weight: 600;
    color: var(--foreground);
  }
  .settings-nav-list {
    display: grid;
    gap: 4px;
  }
  .settings-nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    font-size: 13px;
    color: var(--muted-foreground);
    text-align: left;
    transition: background-color 0.16s ease, color 0.16s ease;
  }
  .settings-nav-item:hover {
    background: var(--accent);
    color: var(--foreground);
  }
  .settings-nav-item.active {
    background: var(--hub-tint);
    color: var(--hub-accent);
    font-weight: 600;
  }
  .settings-nav-footer {
    margin-top: auto;
    padding: 14px 12px 0;
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--muted-foreground);
    border-top: 1px solid var(--border);
  }

  .settings-main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--background);
  }
  .settings-main-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 58px;
    padding: 0 32px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }
  .settings-main-header h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    color: var(--foreground);
  }
  .settings-main-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 28px 36px 48px;
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
  }
  .settings-pane {
    max-width: 740px;
    animation: paneIn var(--motion-duration-enter) var(--motion-ease);
  }
  @keyframes paneIn {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  .pane-desc {
    margin: 0 0 22px;
    font-size: 13px;
    color: var(--muted-foreground);
  }

  .settings-group {
    margin-bottom: 24px;
  }
  .settings-group h3 {
    margin: 0 0 10px;
    font-size: 13px;
    font-weight: 600;
    color: var(--foreground);
  }
  .group-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  .group-header h3 {
    margin: 0;
  }
  .group-actions {
    display: flex;
    gap: 8px;
  }
  .settings-card {
    padding: 18px 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
  }

  .provider-rows {
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--card);
    overflow: hidden;
  }
  .provider-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
    transition: background-color 0.15s ease;
  }
  .provider-row:last-child {
    border-bottom: 0;
  }
  .provider-row:hover {
    background: var(--accent);
  }
  .provider-row.editing {
    background: var(--hub-tint);
  }
  .provider-row-main {
    flex: 1;
    min-width: 0;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .provider-row-title {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .provider-row-title strong {
    font-size: 14px;
    font-weight: 600;
    color: var(--foreground);
  }
  .proto-badge {
    padding: 1px 7px;
    border-radius: 99px;
    font-size: 10px;
    background: var(--muted);
    color: var(--muted-foreground);
  }
  .provider-row-meta {
    font-size: 12px;
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .provider-row-right {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-shrink: 0;
  }
  .key-status {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--muted-foreground);
    font-family: Consolas, monospace;
  }
  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 99px;
    background: var(--muted-foreground);
    opacity: 0.35;
  }
  .status-dot.on {
    background: var(--success);
    opacity: 1;
  }
  .switch-pill {
    position: relative;
    width: 38px;
    height: 22px;
    border-radius: 99px;
    background: var(--muted);
    border: 1px solid var(--border);
    padding: 2px;
    transition: background-color var(--motion-duration-fast) var(--motion-ease), border-color var(--motion-duration-fast) var(--motion-ease);
  }
  .switch-pill.on {
    background: var(--primary);
    border-color: var(--primary);
  }
  .switch-thumb {
    display: block;
    width: 16px;
    height: 16px;
    border-radius: 99px;
    background: var(--primary-foreground);
    transition: transform var(--motion-duration-fast) var(--motion-ease);
  }
  .switch-pill.on .switch-thumb {
    transform: translateX(16px);
  }
  .row-arrow {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    color: var(--muted-foreground);
  }
  .editor-footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }

  .preset-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 16px;
  }
  .row-label {
    font-size: 12px;
    color: var(--muted-foreground);
    flex-shrink: 0;
  }
  .preset-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    padding: 4px 11px;
    border: 1px solid var(--border);
    border-radius: 99px;
    font-size: 11px;
    color: var(--muted-foreground);
    background: var(--background);
    transition: background-color 0.15s ease, color 0.15s ease;
  }
  .chip:hover {
    color: var(--foreground);
    background: var(--accent);
  }

  .ai-form {
    display: grid;
    gap: 14px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .field-label {
    font-size: 12px;
    color: var(--muted-foreground);
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .field-label small {
    font-size: 11px;
    opacity: 0.78;
  }
  .field input,
  .field textarea {
    width: 100%;
    padding: 0 12px;
    border: 1px solid var(--input);
    border-radius: var(--radius-sm);
    background: var(--background);
    color: var(--foreground);
    font-size: 13px;
  }
  .field input {
    height: 36px;
  }
  .field textarea {
    padding: 9px 12px;
    resize: vertical;
    line-height: 1.55;
  }
  .inline-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .inline-row input {
    flex: 1;
    min-width: 0;
  }

  .protocol-tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--muted);
  }
  .protocol-tabs button {
    flex: 1;
    min-width: 78px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--muted-foreground);
    transition: background-color 0.15s ease, color 0.15s ease;
  }
  .protocol-tabs button.active {
    background: var(--background);
    color: var(--foreground);
    font-weight: 600;
  }

  .models-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .clear-models-btn {
    font-size: 11px;
    color: var(--muted-foreground);
    padding: 2px 6px;
    border-radius: var(--radius-sm);
  }
  .clear-models-btn:hover {
    color: var(--foreground);
    background: var(--accent);
  }
  .filter-saved-input {
    height: 32px !important;
    background: var(--muted) !important;
  }
  .saved-models {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 180px;
    overflow-y: auto;
    padding: 2px 0;
  }
  .model-tag {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--border);
    border-radius: 99px;
    background: var(--background);
    overflow: hidden;
  }
  .model-tag.active {
    background: var(--hub-tint);
    border-color: var(--hub-accent);
    color: var(--hub-accent);
  }
  .model-tag-select {
    padding: 5px 11px;
    font-size: 12px;
    color: inherit;
  }
  .model-tag.active .model-tag-select {
    font-weight: 600;
  }
  .model-tag-remove {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 5px 8px 5px 2px;
    color: var(--muted-foreground);
  }
  .model-tag-remove:hover {
    color: var(--destructive);
  }

  .model-empty {
    padding: 12px;
    text-align: center;
    font-size: 12px;
    color: var(--muted-foreground);
  }

  .advanced-box {
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    padding: 10px 14px;
    background: var(--background);
  }
  .advanced-box summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    font-size: 12px;
    color: var(--muted-foreground);
    list-style: none;
  }
  .advanced-body {
    margin-top: 12px;
  }

  .status-msg {
    margin: 14px 0 0;
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
  }
  .status-msg.ok {
    background: var(--hub-tint);
    color: var(--hub-accent);
  }
  .status-msg.err {
    background: hsl(0 84% 60% / 0.12);
    color: var(--destructive);
  }

  .card-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  .card-info {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .card-info strong {
    font-size: 13px;
    color: var(--foreground);
  }
  .card-info span {
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .theme-segmented {
    display: inline-flex;
    gap: 4px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--muted);
  }
  .theme-segmented button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .theme-segmented button.active {
    background: var(--background);
    color: var(--foreground);
    font-weight: 600;
  }
  .actions {
    display: flex;
    gap: 10px;
  }
  .data-path {
    margin: 14px 0 0;
    padding: 10px 12px;
    font-size: 11px;
    background: var(--muted);
    border-radius: var(--radius-sm);
    color: var(--muted-foreground);
    overflow-wrap: anywhere;
  }

  @media (max-width: 720px) {
    .settings-fullscreen {
      grid-template-columns: 1fr;
    }
    .settings-nav {
      border-right: 0;
      border-bottom: 1px solid var(--border);
      padding: 14px;
    }
    .settings-nav-list {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .settings-nav-footer {
      display: none;
    }
    .settings-main-body {
      padding: 20px;
    }
  }
</style>
