<script>
  import { BookOpen, Check, Clock3, GripVertical, Inbox, LayoutGrid, Plus, RefreshCw, Rss, Search, Star } from "lucide-svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Input from "./ui/Input.svelte";
  import OverviewCard from "./OverviewCard.svelte";
  import { createCard, moveCard } from "../overview.js";

  let {
    library = { subscriptions: [], counts: {} },
    cards = [],
    desktop = false,
    refreshing = false,
    revision = 0,
    oncardschange,
    onopen,
    onopenview,
    onaddsubscription,
    onrefresh,
    onnotify,
  } = $props();

  const presets = [
    { view: "unread", title: "未读消息", description: "所有订阅中还没读过的内容", icon: Inbox },
    { view: "all", title: "全部消息", description: "把不同来源的最新消息放在一起", icon: BookOpen },
    { view: "starred", title: "我的收藏", description: "留住值得反复阅读的内容", icon: Star },
    { view: "later", title: "稍后阅读", description: "有空时，接着读", icon: Clock3 },
  ];
  const mediaOptions = [
    { value: "", label: "全部类型" },
    { value: "article", label: "文章" },
    { value: "video", label: "视频" },
    { value: "audio", label: "音频" },
  ];
  const kindLabels = { rss: "RSS", rsshub: "RSSHub", github: "GitHub", hackernews: "Hacker News", newsnow: "热点", bilibili: "哔哩哔哩" };
  let chooserOpen = $state(false);
  let query = $state("");
  let mediaType = $state(/** @type {import('../overview.js').OverviewMediaType} */ (""));
  let selectedKeys = $state([]);
  let scrollHost = $state(null);
  let grid = $state(null);
  let drag = $state(null);
  let announcement = $state("");
  const subscriptions = $derived(library.subscriptions.filter(source =>
    `${source.title} ${source.folder} ${kindLabels[source.kind] || source.kind}`.toLowerCase().includes(query.trim().toLowerCase()),
  ));
  const selectedCount = $derived(selectedKeys.filter(key => !alreadyAdded(key)).length);

  function keyFor(card) {
    return card.type === "subscription" ? `source:${card.subscriptionId}` : `view:${card.view}`;
  }
  function alreadyAdded(key) {
    return cards.some(card => keyFor(card) === key && card.mediaType === mediaType);
  }
  function openChooser() {
    query = "";
    mediaType = "";
    selectedKeys = [];
    chooserOpen = true;
  }
  function toggleSelection(key) {
    if (alreadyAdded(key)) return;
    selectedKeys = selectedKeys.includes(key) ? selectedKeys.filter(item => item !== key) : [...selectedKeys, key];
  }
  function addCards() {
    const additions = selectedKeys.filter(key => !alreadyAdded(key)).map(key => {
      const [type, value] = key.split(":");
      return createCard({ subscriptionId: type === "source" ? Number(value) : null, view: type === "view" ? /** @type {import('../overview.js').OverviewView} */ (value) : "all", mediaType });
    });
    if (!additions.length) return;
    oncardschange?.([...cards, ...additions]);
    chooserOpen = false;
    onnotify?.(`已添加 ${additions.length} 张卡片`);
  }
  function removeCard(id) {
    oncardschange?.(cards.filter(card => card.id !== id));
    announcement = "卡片已移除";
  }

  function startDrag(event, id) {
    if (event.button !== 0 || chooserOpen) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag = { id, pointerId: event.pointerId, x: event.clientX, y: event.clientY, startX: event.clientX, startY: event.clientY, active: false, targetId: null, placement: "before" };
  }
  function updateDrag(event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const active = drag.active || Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) > 6;
    let targetId = null;
    let placement = "before";
    if (active) {
      const target = document.elementFromPoint(event.clientX, event.clientY)?.closest("[data-card-id]");
      if (target instanceof HTMLElement && grid?.contains(target) && target.dataset.cardId !== drag.id) {
        targetId = target.dataset.cardId;
        const rect = target.getBoundingClientRect();
        placement = event.clientY < rect.top + rect.height / 2 ? "before" : "after";
      }
      if (scrollHost) {
        const rect = scrollHost.getBoundingClientRect();
        if (event.clientY < rect.top + 65) scrollHost.scrollTop -= 18;
        else if (event.clientY > rect.bottom - 65) scrollHost.scrollTop += 18;
      }
    }
    drag = { ...drag, x: event.clientX, y: event.clientY, active, targetId, placement };
  }
  function endDrag(event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (drag.active && drag.targetId) {
      oncardschange?.(moveCard(cards, drag.id, drag.targetId, drag.placement));
      announcement = "卡片位置已更新";
    }
    drag = null;
  }
  function cancelDrag(event) {
    if (drag && event.pointerId === drag.pointerId) drag = null;
  }
  function moveByKeyboard(event, id) {
    const index = cards.findIndex(card => card.id === id);
    if (index < 0) return;
    let target = index;
    if (["ArrowLeft", "ArrowUp"].includes(event.key)) target--;
    else if (["ArrowRight", "ArrowDown"].includes(event.key)) target++;
    else if (event.key === "Home") target = 0;
    else if (event.key === "End") target = cards.length - 1;
    else return;
    event.preventDefault();
    if (target < 0 || target >= cards.length || target === index) return;
    oncardschange?.(moveCard(cards, id, cards[target].id, target > index ? "after" : "before"));
    announcement = `卡片已移动到第 ${target + 1} 个位置`;
  }
  function handleKey(event) {
    if (event.key !== "Escape") return;
    if (drag) { drag = null; event.preventDefault(); }
    if (chooserOpen) { chooserOpen = false; event.preventDefault(); }
  }
</script>

<svelte:window onpointermove={updateDrag} onpointerup={endDrag} onpointercancel={cancelDrag} onkeydown={handleKey} />

<section class="overview-scroll" class:reordering={drag?.active} bind:this={scrollHost} aria-label="消息总览">
  <div class="overview-inner">
    <header class="overview-header">
      <div class="welcome">
        <div class="eyebrow"><span class="status-dot"></span> 你的信息工作台</div>
        <h1>关注的事，都在这里。</h1>
        <p>把喜欢的订阅放进卡片，用自己的方式排列。</p>
      </div>
      <div class="header-actions">
        <Button variant="ghost" size="icon" title="刷新消息" aria-label="刷新消息" disabled={!desktop || refreshing} onclick={() => onrefresh?.()}><RefreshCw size={17} class={refreshing ? "spin" : ""} /></Button>
        <Button variant="ghost" size="icon" title="添加卡片" aria-label="添加卡片" onclick={openChooser}><Plus size={18} /></Button>
      </div>
    </header>

    <div class="overview-summary">
      <div class="summary-items"><span><strong>{cards.length}</strong> 张卡片</span><i></i><span><strong>{library.subscriptions.length}</strong> 个订阅</span><i></i><span><strong>{library.counts.unread || 0}</strong> 条未读</span></div>
      <span class="layout-hint"><GripVertical size={12} /> 拖动卡片左上角调整顺序</span>
    </div>

    {#if cards.length}
      <div class="card-grid" bind:this={grid}>
        {#each cards as card (card.id)}
          <div
            class="card-slot"
            class:drop-before={drag?.active && drag.targetId === card.id && drag.placement === "before"}
            class:drop-after={drag?.active && drag.targetId === card.id && drag.placement === "after"}
            data-card-id={card.id}
          >
            <OverviewCard
              {card}
              source={library.subscriptions.find(source => source.id === card.subscriptionId) || null}
              {desktop}
              {revision}
              dragging={drag?.active && drag.id === card.id}
              onremove={() => removeCard(card.id)}
              onopen={(entry) => onopen?.(entry, card)}
              onopenview={() => onopenview?.(card)}
              ondragstart={(event) => startDrag(event, card.id)}
              onmovekey={(event) => moveByKeyboard(event, card.id)}
            />
          </div>
        {/each}
        <button class="add-card-tile" onclick={openChooser}><span><Plus size={22} strokeWidth={1.4} /></span><strong>添加一张卡片</strong><small>订阅、热点、收藏，放在一起</small></button>
      </div>
    {:else}
      <div class="empty-overview">
        <div class="empty-illustration"><span></span><span><LayoutGrid size={30} strokeWidth={1.3} /></span><span></span></div>
        <h2>从第一张卡片开始</h2>
        <p>一个订阅，一张卡片。RSS、热点、视频和收藏，<br />都可以在这里拥有自己的位置。</p>
        <Button onclick={openChooser}><Plus size={15} /> 添加卡片</Button>
        <button class="text-action" onclick={() => onaddsubscription?.()}>先添加一个订阅 <Rss size={12} /></button>
      </div>
    {/if}
    <p class="overview-footnote">{cards.length ? "卡片顺序自动保存，下次打开接着看。" : "按你的节奏，慢慢搭建自己的信息主页。"}</p>
  </div>
</section>

{#if drag?.active}
  <div class="drag-label" style:left={`${drag.x + 16}px`} style:top={`${drag.y + 14}px`}><GripVertical size={13} />松开以放置卡片</div>
{/if}
<span class="screen-reader-only" role="status" aria-live="polite">{announcement}</span>

<Dialog open={chooserOpen} title="添加卡片" class="overview-chooser" onclose={() => (chooserOpen = false)}>
  <p class="chooser-intro">选择你想放在主页的消息来源，可一次添加多张。</p>
  <div class="media-picker" aria-label="卡片内容类型">
    {#each mediaOptions as option (option.value)}<button class:active={mediaType === option.value} aria-pressed={mediaType === option.value} onclick={() => { mediaType = /** @type {import('../overview.js').OverviewMediaType} */ (option.value); selectedKeys = []; }}>{option.label}</button>{/each}
  </div>
  <div class="chooser-search"><Search size={14} /><Input bind:value={query} placeholder="搜索订阅或消息视图" aria-label="搜索可添加的卡片" /></div>
  <div class="chooser-options">
    {#if !query || presets.some(preset => preset.title.includes(query.trim()))}
      <h3>消息视图</h3>
      {#each presets.filter(preset => !query || preset.title.includes(query.trim())) as preset (preset.view)}
        {@const key = `view:${preset.view}`}
        {@const added = alreadyAdded(key)}
        <button class="source-choice" class:chosen={selectedKeys.includes(key)} disabled={added} aria-pressed={selectedKeys.includes(key)} onclick={() => toggleSelection(key)}>
          <span class="choice-icon"><preset.icon size={16} /></span><span class="choice-copy"><strong>{preset.title}</strong><small>{preset.description}</small></span><span class="choice-check" class:checked={added || selectedKeys.includes(key)}>{#if added}<span>已添加</span>{:else if selectedKeys.includes(key)}<Check size={13} />{:else}<Plus size={13} />{/if}</span>
        </button>
      {/each}
    {/if}
    <h3>我的订阅 <span>{subscriptions.length}</span></h3>
    {#each subscriptions as source (source.id)}
      {@const key = `source:${source.id}`}
      {@const added = alreadyAdded(key)}
      <button class="source-choice" class:chosen={selectedKeys.includes(key)} disabled={added} aria-pressed={selectedKeys.includes(key)} onclick={() => toggleSelection(key)}>
        <span class="choice-icon"><Rss size={16} /></span><span class="choice-copy"><strong>{source.title}</strong><small>{source.folder ? `${source.folder} · ` : ""}{kindLabels[source.kind] || "订阅消息"}</small></span><span class="choice-check" class:checked={added || selectedKeys.includes(key)}>{#if added}<span>已添加</span>{:else if selectedKeys.includes(key)}<Check size={13} />{:else}<Plus size={13} />{/if}</span>
      </button>
    {:else}
      <p class="no-sources">{query ? "没有找到匹配的订阅。" : "还没有订阅，可以先添加一个喜欢的来源。"}</p>
    {/each}
  </div>
  <div class="chooser-bottom"><button class="text-action" onclick={() => { chooserOpen = false; onaddsubscription?.(); }}><Plus size={12} /> 新增订阅</button><Button size="sm" disabled={!selectedCount} onclick={addCards}>添加{selectedCount ? ` ${selectedCount} 张卡片` : "到主页"}</Button></div>
</Dialog>

<style>
  .overview-scroll { height: 100%; min-height: 0; overflow: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: var(--border) transparent; background: var(--background); }
  .overview-inner { max-width: 1920px; margin: 0 auto; padding: 38px 36px 18px; }
  .overview-header { display: flex; align-items: flex-end; justify-content: space-between; gap: 24px; margin-bottom: 30px; }
  .eyebrow { display: flex; align-items: center; gap: 7px; margin-bottom: 15px; color: var(--muted-foreground); font-size: 10px; letter-spacing: 1px; }
  .status-dot { width: 5px; height: 5px; border-radius: 50%; background: var(--foreground); }
  .welcome h1 { margin: 0 0 10px; font-size: 27px; font-weight: 550; letter-spacing: 0.6px; line-height: 1.4; color: var(--foreground); }
  .welcome p { margin: 0; color: var(--muted-foreground); font-size: 12px; line-height: 1.8; }
  .header-actions { display: flex; align-items: center; gap: 8px; padding-bottom: 3px; flex: none; }
  .header-actions :global(.button.default:hover) { background: color-mix(in srgb, var(--primary) 88%, var(--background)); }
  .overview-summary { display: flex; align-items: center; justify-content: space-between; gap: 15px; margin-bottom: 16px; padding-bottom: 15px; border-bottom: 1px solid var(--border); font-size: 10px; color: var(--muted-foreground); }
  .summary-items { display: flex; align-items: center; gap: 12px; }
  .summary-items strong { color: var(--foreground); font-size: 11px; font-weight: 500; font-variant-numeric: tabular-nums; margin-right: 3px; }
  .summary-items i { height: 10px; width: 1px; background: var(--border); }
  .layout-hint { display: flex; align-items: center; gap: 5px; }
  .card-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 310px), 1fr)); gap: 18px; align-items: start; }
  .card-slot { min-width: 0; position: relative; border-radius: 12px; }
  .card-slot.drop-before::before, .card-slot.drop-after::after { content: ""; position: absolute; left: 6px; right: 6px; height: 3px; background: var(--foreground); border-radius: 2px; z-index: 2; pointer-events: none; }
  .card-slot.drop-before::before { top: -10px; }
  .card-slot.drop-after::after { bottom: -10px; }
  .reordering { user-select: none; }
  .add-card-tile { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; min-height: 180px; height: 100%; max-height: 410px; border: 1px dashed var(--border); border-radius: 12px; color: var(--muted-foreground); background: transparent; }
  .add-card-tile:hover { background: color-mix(in srgb, var(--accent) 35%, var(--background)); border-color: var(--ring); color: var(--foreground); }
  .add-card-tile > span { display: grid; place-items: center; width: 38px; height: 38px; border: 1px solid var(--border); border-radius: 10px; }
  .add-card-tile strong { font-size: 12px; font-weight: 500; }
  .add-card-tile small { font-size: 10px; }
  .overview-footnote { margin: 26px 0 5px; text-align: center; color: var(--muted-foreground); font-size: 10px; line-height: 1.7; }
  .empty-overview { min-height: 430px; display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 35px 20px; text-align: center; border: 1px dashed var(--border); border-radius: 14px; }
  .empty-illustration { display: flex; align-items: center; margin-bottom: 25px; }
  .empty-illustration > span { width: 45px; height: 64px; border: 1px solid var(--border); border-radius: 8px; background: var(--card); transform: rotate(-10deg); }
  .empty-illustration > span:nth-child(2) { display: grid; place-items: center; width: 76px; height: 83px; margin: 0 -6px; z-index: 1; transform: none; color: var(--muted-foreground); }
  .empty-illustration > span:last-child { transform: rotate(10deg); }
  .empty-overview h2 { margin: 0 0 10px; color: var(--foreground); font-size: 19px; font-weight: 500; }
  .empty-overview p { margin: 0 0 22px; color: var(--muted-foreground); font-size: 12px; line-height: 1.9; }
  .text-action { display: inline-flex; align-items: center; justify-content: center; gap: 6px; padding: 6px 0; color: var(--muted-foreground); font-size: 11px; }
  .text-action:hover { color: var(--foreground); }
  .empty-overview > .text-action { margin-top: 11px; }
  .drag-label { position: fixed; display: flex; align-items: center; gap: 6px; z-index: 60; padding: 9px 12px; background: var(--primary); color: var(--primary-foreground); border-radius: 7px; box-shadow: 0 5px 20px hsl(0 0% 0% / 0.2); pointer-events: none; font-size: 11px; }
  .screen-reader-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .chooser-intro { margin: -5px 0 17px; font-size: 11px; color: var(--muted-foreground); line-height: 1.8; }
  .media-picker { display: flex; align-items: center; gap: 3px; padding: 3px; margin-bottom: 13px; background: var(--muted); border-radius: 7px; }
  .media-picker button { flex: 1; padding: 7px 4px; font-size: 11px; border-radius: 5px; color: var(--muted-foreground); }
  .media-picker button.active { background: var(--background); color: var(--foreground); box-shadow: 0 1px 3px hsl(0 0% 0% / 0.08); }
  .chooser-search { display: flex; align-items: center; gap: 8px; padding: 0 10px; border: 1px solid var(--border); border-radius: 6px; color: var(--muted-foreground); }
  .chooser-search:focus-within { border-color: var(--ring); }
  .chooser-search :global(input) { border: 0; padding: 0; font-size: 11px; }
  .chooser-search :global(input:focus-visible) { outline: none; }
  .chooser-options { max-height: min(47vh, 430px); overflow: auto; padding: 0 1px 4px; margin: 13px -3px 0; scrollbar-width: thin; scrollbar-color: var(--border) transparent; }
  .chooser-options h3 { display: flex; justify-content: space-between; margin: 16px 4px 8px; font-size: 10px; font-weight: 500; color: var(--muted-foreground); }
  .chooser-options h3:first-child { margin-top: 3px; }
  .source-choice { display: flex; align-items: center; gap: 10px; width: 100%; text-align: left; padding: 10px 9px; margin-bottom: 3px; border: 1px solid transparent; border-radius: 7px; }
  .source-choice:hover { background: var(--accent); }
  .source-choice.chosen { background: var(--accent); border-color: var(--border); }
  .source-choice:disabled { opacity: 0.5; }
  .choice-icon { display: grid; place-items: center; color: var(--muted-foreground); width: 28px; height: 28px; flex: none; }
  .choice-copy { flex: 1; min-width: 0; }
  .choice-copy strong { display: block; font-size: 11px; font-weight: 500; color: var(--foreground); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .choice-copy small { display: block; margin-top: 4px; color: var(--muted-foreground); font-size: 10px; line-height: 1.6; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .choice-check { display: grid; place-items: center; min-width: 22px; height: 22px; color: var(--muted-foreground); border: 1px solid var(--border); border-radius: 5px; flex: none; }
  .choice-check.checked { color: var(--foreground); }
  .choice-check > span { font-size: 9px; padding: 0 5px; }
  .chooser-bottom { display: flex; align-items: center; justify-content: space-between; gap: 15px; padding-top: 16px; margin-top: 10px; border-top: 1px solid var(--border); }
  .no-sources { padding: 14px 8px; margin: 0; color: var(--muted-foreground); font-size: 11px; line-height: 1.8; }
  @media (max-width: 1050px) { .overview-inner { padding: 28px 24px 16px; } .overview-header { gap: 16px; } .welcome h1 { font-size: 24px; } .layout-hint { display: none; } .card-grid { gap: 15px; } }
  @media (max-width: 700px) { .overview-inner { padding: 22px 16px 14px; } .overview-header { align-items: flex-start; flex-direction: column; gap: 16px; margin-bottom: 22px; } .welcome h1 { font-size: 22px; } .header-actions { width: 100%; } .card-grid { grid-template-columns: 1fr; } }
</style>
