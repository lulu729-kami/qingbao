<script>
  import { cn } from "../../utils.js";

  let { class: className = "", children, ...rest } = $props();
</script>

<label {...rest} class={cn("label", className)}>
  {@render children?.()}
</label>

<style>
  .label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 500;
    line-height: 1.4;
    color: var(--foreground);
  }
</style>
