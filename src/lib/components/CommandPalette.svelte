<script>
  import { tick } from "svelte";
  import { Command, Search } from "lucide-svelte";

  let {
    open = $bindable(false),
    items = [],
  } = $props();

  let query = $state("");
  let activeIndex = $state(0);
  let inputEl = $state(null);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items.slice(0, 24);
    return items
      .filter((item) =>
        `${item.label} ${item.group || ""} ${item.keywords || ""}`
          .toLowerCase()
          .includes(q),
      )
      .slice(0, 24);
  });

  $effect(() => {
    if (open) {
      query = "";
      activeIndex = 0;
      tick().then(() => inputEl?.focus());
    }
  });

  $effect(() => {
    if (activeIndex >= filtered.length) {
      activeIndex = Math.max(0, filtered.length - 1);
    }
  });

  function runItem(item) {
    if (!item) return;
    open = false;
    item.run?.();
  }

  function handleKeydown(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      open = false;
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (filtered.length) activeIndex = (activeIndex + 1) % filtered.length;
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      if (filtered.length) activeIndex = (activeIndex - 1 + filtered.length) % filtered.length;
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      runItem(filtered[activeIndex]);
    }
  }
</script>

{#if open}
  <div class="cmd-backdrop" role="presentation" onclick={() => (open = false)}>
    <div
      class="cmd-dialog"
      role="dialog"
      aria-modal="true"
      aria-label="命令面板"
      tabindex="-1"
      onclick={(event) => event.stopPropagation()}
      onkeydown={handleKeydown}
    >
      <div class="cmd-input-row">
        <Search size={15} />
        <input
          bind:this={inputEl}
          bind:value={query}
          type="text"
          placeholder="输入命令、视图、分类或订阅源名称…"
          aria-label="搜索命令或导航目标"
        />
        <span class="cmd-shortcut-hint"><Command size={11} /> Esc 关闭</span>
      </div>
      <div class="cmd-list" role="listbox" aria-label="可用命令">
        {#if filtered.length === 0}
          <div class="cmd-empty">没有匹配的命令或订阅源</div>
        {:else}
          {#each filtered as item, index (item.id)}
            <button
              type="button"
              role="option"
              aria-selected={index === activeIndex}
              class="cmd-item"
              class:active={index === activeIndex}
              onmouseenter={() => (activeIndex = index)}
              onclick={() => runItem(item)}
            >
              <span class="cmd-group">{item.group}</span>
              <span class="cmd-label">{item.label}</span>
              {#if item.hint}
                <span class="cmd-hint">{item.hint}</span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .cmd-backdrop {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: min(16vh, 120px);
    background: rgba(15, 16, 24, 0.36);
    backdrop-filter: blur(2px);
  }
  .cmd-dialog {
    width: min(560px, calc(100vw - 32px));
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 12px;
    box-shadow: var(--shadow-soft);
    overflow: hidden;
  }
  .cmd-input-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--border);
    color: var(--muted-foreground);
  }
  .cmd-input-row input {
    flex: 1;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--foreground);
    font-size: 13.5px;
  }
  .cmd-shortcut-hint {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--muted-foreground);
    white-space: nowrap;
  }
  .cmd-list {
    max-height: 340px;
    overflow-y: auto;
    padding: 6px;
    display: grid;
    gap: 2px;
  }
  .cmd-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border-radius: 7px;
    text-align: left;
    font-size: 13px;
    color: var(--foreground);
  }
  .cmd-item.active {
    background: var(--hub-tint);
    color: var(--hub-accent);
  }
  .cmd-group {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 4px;
    background: var(--muted);
    color: var(--muted-foreground);
    flex-shrink: 0;
  }
  .cmd-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cmd-hint {
    font-size: 11px;
    color: var(--muted-foreground);
    flex-shrink: 0;
  }
  .cmd-empty {
    padding: 24px 12px;
    text-align: center;
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
</style>
