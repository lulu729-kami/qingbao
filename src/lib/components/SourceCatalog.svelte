<script>
  import Button from "./ui/Button.svelte";
  import Input from "./ui/Input.svelte";
  import { sourceKindLabels } from "../sources.js";

  let { sources = [], busy = false, onselect } = $props();

  let search = $state("");
  let category = $state("");
  let categories = $derived([...new Set(sources.map((source) => source.category))]);
  let visibleSources = $derived.by(() => {
    const query = search.trim().toLocaleLowerCase();
    return sources.filter((source) => {
      if (category && source.category !== category) return false;
      return [
        source.title,
        source.description,
        source.category,
        source.note || "",
        source.url,
        sourceKindLabels[source.kind] || source.kind,
      ]
        .join(" ")
        .toLocaleLowerCase()
        .includes(query);
    });
  });
</script>

<div class="catalog">
  <label class="search-label" for="catalog-search">查找订阅源</label>
  <Input
    id="catalog-search"
    type="search"
    placeholder="搜索名称、主题或平台"
    bind:value={search}
    disabled={busy}
  />

  <div class="categories" role="group" aria-label="订阅源分类">
    <button
      type="button"
      class:active={!category}
      aria-pressed={!category}
      disabled={busy}
      onclick={() => (category = "")}
    >全部</button>
    {#each categories as name (name)}
      <button
        type="button"
        class:active={category === name}
        aria-pressed={category === name}
        disabled={busy}
        onclick={() => (category = name)}
      >{name}</button>
    {/each}
  </div>

  <p class="result-count" aria-live="polite">{visibleSources.length} 个来源可选</p>
  <ul class="sources" aria-label="推荐订阅源">
    {#each visibleSources as source (source.id)}
      <li class="source">
        <div class="source-info">
          <div class="source-heading">
            <strong>{source.title}</strong>
            <span class="badge">{sourceKindLabels[source.kind] || source.kind}</span>
          </div>
          <p class="description">{source.description}</p>
          {#if source.note}<p class="source-note">{source.note}</p>{/if}
        </div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={busy}
          aria-label={`选择 ${source.title}`}
          onclick={() => onselect?.(source)}
        >选择</Button>
      </li>
    {:else}
      <li class="empty">没有找到匹配的来源，试试其他关键词或分类。</li>
    {/each}
  </ul>
</div>

<style>
  .catalog {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .search-label {
    margin-bottom: 7px;
    font-size: 12px;
    font-weight: 500;
    color: var(--foreground);
  }
  .categories {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  .categories button {
    padding: 5px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .categories button:hover,
  .categories button.active {
    background: var(--accent);
    color: var(--foreground);
  }
  .categories button.active {
    border-color: var(--ring);
  }
  .result-count {
    margin: 14px 0 8px;
    font-size: 11px;
    color: var(--muted-foreground);
  }
  .sources {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 300px;
    overflow-y: auto;
    overscroll-behavior: contain;
    margin: 0;
    padding: 2px;
    list-style: none;
  }
  .source {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
  }
  .source-info {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .source-heading {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }
  .source-heading strong {
    font-size: 12px;
    font-weight: 600;
    line-height: 1.6;
  }
  .badge {
    padding: 1px 5px;
    border-radius: var(--radius-sm);
    background: var(--muted);
    color: var(--muted-foreground);
    font-size: 9px;
    line-height: 1.6;
    white-space: nowrap;
  }
  .description,
  .source-note {
    margin: 5px 0 0;
    font-size: 11px;
    line-height: 1.65;
    color: var(--muted-foreground);
  }
  .source-note {
    font-size: 10px;
  }
  .source :global(.button) {
    flex-shrink: 0;
  }
  .empty {
    padding: 28px 16px;
    border: 1px dashed var(--border);
    border-radius: var(--radius-md);
    font-size: 12px;
    line-height: 1.8;
    text-align: center;
    color: var(--muted-foreground);
  }
</style>
