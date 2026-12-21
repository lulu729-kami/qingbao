<script>
  import { cn } from "../../utils.js";

  let { class: className = "", value = $bindable(""), ...rest } = $props();
</script>

<input bind:value {...rest} class={cn("input", className)} />

<style>
  .input {
    display: flex;
    width: 100%;
    min-width: 0;
    height: 34px;
    padding: 0 12px;
    font-size: 13px;
    color: var(--foreground);
    background: transparent;
    border: 1px solid var(--input);
    border-radius: var(--radius-md);
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .input::placeholder {
    color: var(--muted-foreground);
  }
  .input:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
  .input:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
