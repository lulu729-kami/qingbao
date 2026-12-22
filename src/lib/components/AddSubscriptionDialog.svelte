<script>
  import { tick } from "svelte";
  import { AlertCircle, BookOpen, Compass, Flame, Github, Globe, LoaderCircle, Newspaper, Plus, Rss, Video } from "lucide-svelte";
  import { githubDiscoveryQuery, hackerNewsBoards, linuxdoPresets, newsnowSources, sources } from "../sources.js";
  import SourceCatalog from "./SourceCatalog.svelte";
  import Button from "./ui/Button.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Tabs from "./ui/Tabs.svelte";

  let {
    open = false,
    busy = false,
    desktop = false,
    error = $bindable(""),
    mode = $bindable("catalog"),
    kind = $bindable("rss"),
    githubMode = $bindable("releases"),
    url = $bindable(""),
    title = $bindable(""),
    folder = $bindable(""),
    rsshubUrl = $bindable("https://rsshub.app"),
    newsnowUrl = $bindable("https://newsnow.busiyi.world"),
    allowPrivateNetwork = $bindable(false),
    linkOnly = $bindable(false),
    onclose,
    onsubmit,
  } = $props();

  const kindOptions = [
    { value: "rss", label: "网站 / RSS", icon: Rss },
    { value: "linuxdo", label: "LINUX DO", icon: Globe },
    { value: "rsshub", label: "RSSHub", icon: Compass },
    { value: "bilibili", label: "B 站 UP 主", icon: Video },
    { value: "github", label: "GitHub 项目", icon: Github },
    { value: "hackernews", label: "Hacker News", icon: Newspaper },
    { value: "newsnow", label: "热榜聚合", icon: Flame },
    { value: "openalex", label: "OpenAlex 学术", icon: BookOpen },
  ];
  const modeOptions = [
    { value: "catalog", label: "推荐来源" },
    { value: "manual", label: "手动添加" },
  ];
  let sourceNote = $state("");

  $effect(() => {
    if (!open) sourceNote = "";
  });

  async function selectSource(source) {
    kind = source.kind;
    githubMode = source.kind === "github" && source.url.startsWith("search:") ? "search" : "releases";
    url = githubMode === "search" ? source.url.slice("search:".length) : source.url;
    title = source.title;
    folder = source.folder || source.category;
    linkOnly = source.linkOnly;
    allowPrivateNetwork = false;
    sourceNote = source.note || "";
    error = "";
    mode = "manual";
    await tick();
    document.getElementById("source-url")?.focus();
  }

  function changeKind(next) {
    if (kind === next) return;
    kind = next;
    githubMode = "releases";
    url =
      next === "hackernews"
        ? "top"
        : next === "newsnow"
          ? "zhihu"
          : next === "linuxdo"
            ? linuxdoPresets[0].value
            : "";
    title = next === "linuxdo" ? linuxdoPresets[0].title : "";
    folder = next === "linuxdo" ? "LINUX DO RSS" : "";
    linkOnly = next === "hackernews" || next === "newsnow";
    allowPrivateNetwork = false;
    sourceNote = "";
    error = "";
  }

  function applyLinuxdoPreset(presetUrl) {
    if (!presetUrl) {
      url = "";
      title = "";
      return;
    }
    const found = linuxdoPresets.find((item) => item.value === presetUrl);
    url = presetUrl;
    if (found) title = found.title;
    if (!folder.trim()) folder = "LINUX DO RSS";
  }

  function changeGithubMode(next) {
    if (githubMode === next) return;
    githubMode = next;
    url = next === "search" ? githubDiscoveryQuery : "";
    title = "";
    linkOnly = next === "search";
    sourceNote = "";
    error = "";
  }
</script>

<Dialog {open} title="添加订阅" closable={!busy} onclose={onclose}>
  <fieldset class="mode-switch" disabled={busy}>
    <Tabs options={modeOptions} bind:value={mode} onchange={() => (error = "")} />
  </fieldset>

  {#if mode === "catalog"}
    <p class="catalog-hint">NewsHub 日报与精选、项目发布、热门榜单及科技资讯，选择后可修改名称与文件夹。</p>
    <SourceCatalog {sources} {busy} onselect={selectSource} />
    <p class="hint">GitHub 和 HN 通过官方 API 直连；热榜聚合使用 NewsNow，RSSHub 来源使用 RSSHub 实例。仅在确认添加后写入资料库。</p>
    <footer class="footer">
      <Button variant="outline" disabled={busy} onclick={() => onclose?.()}>关闭</Button>
      <Button disabled={busy} onclick={() => (mode = "manual")}>手动填写地址</Button>
    </footer>
  {:else}
    <form class="form" onsubmit={(event) => onsubmit?.(event)}>
      <fieldset class="form-fields" disabled={busy}>
        <Tabs
          options={kindOptions}
          value={kind}
          class="kind-tabs"
          onchange={changeKind}
        />

    {#if kind === "github"}
      <div class="field">
        <Label for="github-mode">订阅内容</Label>
        <select
          id="github-mode"
          class="source-select"
          tabindex="0"
          value={githubMode}
          onchange={(event) => changeGithubMode(event.currentTarget.value)}
        >
          <option value="releases">项目版本与发布说明</option>
          <option value="search">项目发现（按 Stars 排序）</option>
        </select>
      </div>
    {/if}

    {#if kind === "linuxdo"}
      <div class="field">
        <Label for="linuxdo-preset">快捷预设</Label>
        <select
          id="linuxdo-preset"
          class="source-select"
          tabindex="0"
          value={linuxdoPresets.some((item) => item.value === url) ? url : ""}
          onchange={(event) => applyLinuxdoPreset(event.currentTarget.value)}
        >
          {#each linuxdoPresets as preset (preset.value)}
            <option value={preset.value}>{preset.label}</option>
          {/each}
          <option value="">自定义帖子 / 分类 / 标签链接…</option>
        </select>
      </div>
    {/if}

    <div class="field">
      <Label for="source-url">
        {kind === "bilibili"
          ? "UP 主主页链接或 UID"
          : kind === "linuxdo"
          ? "LINUX DO RSS 或论坛链接"
          : kind === "rsshub"
          ? "RSSHub 路由"
          : kind === "github"
          ? githubMode === "search" ? "仓库搜索条件" : "GitHub 仓库"
          : kind === "hackernews"
          ? "Hacker News 榜单"
          : kind === "newsnow"
          ? "热榜来源"
          : kind === "openalex"
          ? "检索主题或 OpenAlex API 地址"
          : "网站或订阅地址"}
      </Label>
      {#if kind === "hackernews"}
        <select id="source-url" class="source-select" tabindex="0" required bind:value={url}>
          {#each hackerNewsBoards as board (board.value)}
            <option value={board.value}>{board.label}</option>
          {/each}
        </select>
      {:else if kind === "newsnow"}
        <select id="source-url" class="source-select" tabindex="0" required bind:value={url}>
          {#each newsnowSources as source (source.value)}
            <option value={source.value}>{source.label}</option>
          {/each}
        </select>
      {:else}
        <Input
          id="source-url"
          required
          bind:value={url}
          placeholder={kind === "bilibili"
            ? "https://space.bilibili.com/… 或 UID"
            : kind === "linuxdo"
            ? "https://linux.do/latest.rss 或帖子/分类/标签链接"
            : kind === "rsshub"
            ? "/v2ex/topics/hot"
            : kind === "github"
            ? githubMode === "search" ? "is:public 或 topic:machine-learning" : "tauri-apps/tauri 或 https://github.com/owner/repo"
            : kind === "openalex"
            ? "LLM agent 或 https://api.openalex.org/works?..."
            : "https://example.com/feed.xml"}
        />
      {/if}
    </div>
    <p class="hint">
      {kind === "bilibili"
        ? "通过 RSSHub 获取新投稿。来源可用性取决于所用实例。"
        : kind === "linuxdo"
        ? "支持 latest.rss、top.rss、帖子（如 /t/topic/16266.rss，贴带楼层链接会自动去楼层）、分类（/c/feedback/2.rss）与标签（/tag/chatgpt.rss）。优先直连/FlareSolverr，未开启时自动借用侧边栏浏览器的登录态拉取。"
        : kind === "rsshub"
        ? "填写以 / 开头的路由，可带查询参数。完整订阅网址也可以在「网站 / RSS」中添加。"
        : kind === "github"
        ? githubMode === "search"
          ? "默认搜索全部公开项目，不限制语言或最低 Stars。可填写 topic:machine-learning 等主题条件；结果按 Stars 排序，不是 Trending 日榜。使用官方 API，匿名请求有配额限制。"
          : "直接获取公开仓库的 Releases 与发布说明，无需 RSSHub 或登录。GitHub 匿名 API 有配额限制，遇到限流可稍后重试。"
        : kind === "hackernews"
        ? "直接连接 Hacker News 官方 API，获取榜单、分数与评论数，无需配置密钥。默认点开条目阅读原网页。"
        : kind === "newsnow"
        ? "通过 NewsNow 聚合 API 获取热榜，支持公共或自建实例。榜单可能来自缓存，来源不可用时会显示刷新错误。"
        : kind === "openalex"
        ? "直连 OpenAlex 开放学术目录 API，默认拉取最近预印本与数据集（含作者、被引数与还原摘要），无需密钥即可参与本地 RAG 与简报。"
        : "支持 RSS、Atom 和 JSON Feed，也可以尝试自动发现网站的订阅。NewsHub 资讯页、日报页可直接粘贴，保留所选主题。"}
    </p>

    {#if kind === "bilibili" || kind === "rsshub"}
      <div class="field">
        <Label for="rsshub-url">RSSHub 实例地址</Label>
        <Input
          id="rsshub-url"
          required
          type="url"
          bind:value={rsshubUrl}
          placeholder="https://rsshub.app"
        />
      </div>
      <p class="hint">使用无查询参数的实例根地址，支持自建服务的子路径。公共实例可能限流或拒绝请求；访问本地实例时请勾选下方内网选项。</p>
    {/if}
    {#if kind === "newsnow"}
      <div class="field">
        <Label for="newsnow-url">NewsNow 实例地址</Label>
        <Input
          id="newsnow-url"
          required
          type="url"
          bind:value={newsnowUrl}
          placeholder="https://newsnow.busiyi.world"
        />
      </div>
      <p class="hint">填写实例根地址，不含 /api/s 或查询参数；支持自建服务的子路径。访问本地实例时请勾选下方内网选项。</p>
    {/if}
    {#if sourceNote}<p class="source-note">{sourceNote}</p>{/if}

    <div class="row">
      <div class="field">
        <Label for="source-title">名称 <span class="optional">可选</span></Label>
        <Input id="source-title" bind:value={title} placeholder="自动获取" />
      </div>
      <div class="field">
        <Label for="source-folder">
          文件夹 <span class="optional">可选</span>
        </Label>
        <Input id="source-folder" bind:value={folder} placeholder="我的订阅" />
      </div>
    </div>

    <label class="check-row">
      <Checkbox bind:checked={allowPrivateNetwork} />
      <span>允许连接本地或内网订阅服务</span>
    </label>
    {#if kind !== "bilibili"}
      <label class="check-row">
        <Checkbox bind:checked={linkOnly} />
        <span>点开条目直接打开原网页（排行榜、聚合类订阅）</span>
      </label>
    {/if}
      </fieldset>

    {#if error}
      <div class="alert">
        <AlertCircle size={15} /><span>{error}</span>
      </div>
    {/if}
    {#if !desktop}
      <p class="note">请在桌面应用中添加订阅。</p>
    {/if}

    <footer class="footer">
      <Button variant="outline" disabled={busy} onclick={() => onclose?.()}>
        取消
      </Button>
      <Button type="submit" disabled={busy || !desktop}>
        {#if busy}<LoaderCircle size={14} class="spin" />{:else}<Plus
            size={14}
          />{/if}
        {busy ? "正在添加" : "添加订阅"}
      </Button>
    </footer>
    </form>
  {/if}
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
  }
  .mode-switch,
  .form-fields {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .mode-switch {
    margin-bottom: 18px;
  }
  .catalog-hint {
    margin: 0 0 16px;
    font-size: 12px;
    line-height: 1.8;
    color: var(--muted-foreground);
  }
  .source-note {
    margin: 12px 0 0;
    padding: 9px 11px;
    border-radius: var(--radius-md);
    background: var(--muted);
    color: var(--muted-foreground);
    font-size: 11px;
    line-height: 1.7;
  }
  .form :global(.kind-tabs) {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    width: 100%;
    margin-bottom: 4px;
  }
  .form :global(.kind-tabs .tab) {
    min-width: 0;
    padding: 7px 6px;
    font-size: 11px;
  }
  .source-select {
    width: 100%;
    min-width: 0;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--input);
    border-radius: var(--radius-md);
    background: var(--background);
    color: var(--foreground);
    font-size: 13px;
  }
  .source-select:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 7px;
    margin-top: 15px;
  }
  .hint {
    margin: 8px 0 0;
    font-size: 11px;
    line-height: 1.7;
    color: var(--muted-foreground);
  }
  .row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }
  .optional {
    font-size: 10px;
    font-weight: 400;
    color: var(--muted-foreground);
  }
  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 18px;
    font-size: 12px;
    color: var(--foreground);
    cursor: pointer;
  }
  .alert {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-top: 16px;
    padding: 10px 12px;
    border: 1px solid hsl(0 84.2% 60.2% / 0.25);
    border-radius: var(--radius-md);
    background: hsl(0 84.2% 60.2% / 0.07);
    color: hsl(0 72% 41%);
    font-size: 11px;
    line-height: 1.6;
    overflow-wrap: anywhere;
  }
  .alert :global(svg) {
    margin-top: 2px;
    flex-shrink: 0;
  }
  :global(.dark) .alert {
    border-color: hsl(0 63% 41% / 0.4);
    background: hsl(0 63% 41% / 0.12);
    color: hsl(0 84% 68%);
  }
  .note {
    margin: 16px 0 0;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 24px;
  }
</style>
