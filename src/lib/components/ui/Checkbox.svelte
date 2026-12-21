<script>
  import { cn } from "../../utils.js";

  let { class: className = "", checked = $bindable(false), ...rest } = $props();
</script>

<input type="checkbox" bind:checked {...rest} class={cn("checkbox", className)} />

<style>
  .checkbox {
    appearance: none;
    margin: 0;
    flex-shrink: 0;
    width: 15px;
    height: 15px;
    border: 1px solid var(--input);
    border-radius: 4px;
    background: var(--background);
    cursor: pointer;
    transition:
      background 0.15s,
      border-color 0.15s;
  }
  .checkbox:checked {
    background-color: var(--primary);
    border-color: var(--primary);
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23fafafa' stroke-width='3' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M20 6 9 17l-5-5'/%3E%3C/svg%3E");
    background-size: 11px;
    background-position: center;
    background-repeat: no-repeat;
  }
  /* 暗色下主按钮为浅色，勾选标记换成深色 */
  :global(.dark) .checkbox:checked {
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%23171717' stroke-width='3' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M20 6 9 17l-5-5'/%3E%3C/svg%3E");
  }
</style>
