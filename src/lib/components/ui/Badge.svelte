<script>
  import { cn } from "../../utils.js";

  let { class: className = "", variant = "secondary", children, ...rest } = $props();
</script>

<span
  {...rest}
  class={cn("badge", className)}
  class:default={variant === "default"}
  class:secondary={variant === "secondary"}
  class:outline={variant === "outline"}
>
  {@render children?.()}
</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    width: fit-content;
    white-space: nowrap;
    padding: 2px 9px;
    border-radius: 999px;
    font-size: 10px;
    font-weight: 500;
    line-height: 1.6;
  }
  .badge :global(svg) {
    flex-shrink: 0;
  }
  .default {
    background: var(--primary);
    color: var(--primary-foreground);
  }
  .secondary {
    background: var(--secondary);
    color: var(--secondary-foreground);
  }
  .outline {
    border: 1px solid var(--border);
    background: transparent;
    color: var(--muted-foreground);
  }
</style>
