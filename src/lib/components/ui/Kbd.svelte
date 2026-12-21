<script>
  let { children } = $props();
</script>

<kbd class="kbd">{@render children?.()}</kbd>

<style>
  .kbd {
    font-family: inherit;
    font-size: 10px;
    white-space: nowrap;
    padding: 2px 6px;
    border: 1px solid var(--border);
    border-radius: 4px;
    background: var(--muted);
    color: var(--muted-foreground);
    pointer-events: none;
  }
</style>
