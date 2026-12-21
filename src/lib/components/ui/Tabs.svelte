<script>
  import { cn } from "../../utils.js";

  let {
    options = [],
    value = $bindable(""),
    variant = "segmented",
    class: className = "",
    onchange,
    ...rest
  } = $props();
</script>

<div
  {...rest}
  class={cn("tabs", className)}
  class:underline={variant === "underline"}
  role="tablist"
>
  {#each options as option (option.value)}
    <button
      type="button"
      role="tab"
      aria-selected={value === option.value}
      class="tab"
      class:active={value === option.value}
      onclick={() => {
        value = option.value;
        onchange?.(option.value);
      }}
    >
      {#if option.icon}<option.icon size={14} />{/if}
      <span>{option.label}</span>
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    background: var(--muted);
    border-radius: var(--radius-md);
  }
  .tab {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 6px 12px;
    border-radius: calc(var(--radius-md) - 2px);
    font-size: 12px;
    color: var(--muted-foreground);
    white-space: nowrap;
    transition:
      background 0.15s,
      color 0.15s;
  }
  .tab:hover {
    color: var(--foreground);
  }
  .tab.active {
    background: var(--background);
    color: var(--foreground);
    font-weight: 500;
    box-shadow: 0 1px 2px hsl(240 10% 3.9% / 0.07);
  }

  .underline {
    padding: 0;
    gap: 18px;
    background: transparent;
    border-radius: 0;
    border-bottom: 1px solid var(--border);
  }
  .underline .tab {
    padding: 6px 1px 9px;
    margin-bottom: -1px;
    border-radius: 0;
    border-bottom: 2px solid transparent;
  }
  .underline .tab.active {
    background: transparent;
    box-shadow: none;
    border-bottom-color: var(--primary);
  }
</style>
