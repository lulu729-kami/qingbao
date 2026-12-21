<script>
  import { Check, X } from "lucide-svelte";

  let { message = "", ondismiss } = $props();
</script>

{#if message}
  <div class="toast" role="status">
    <Check size={15} />
    <span>{message}</span>
    <button class="close" title="关闭提示" onclick={() => ondismiss?.()}>
      <X size={14} />
    </button>
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    bottom: 24px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 50;
    display: flex;
    align-items: center;
    gap: 10px;
    max-width: min(650px, calc(100vw - 50px));
    padding: 9px 10px 9px 14px;
    border-radius: var(--radius-lg);
    background: var(--primary);
    color: var(--primary-foreground);
    font-size: 12px;
    box-shadow: 0 10px 30px hsl(240 10% 3.9% / 0.25);
    overflow-wrap: anywhere;
  }
  .toast span {
    flex: 1;
  }
  .close {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    color: hsl(0 0% 98% / 0.7);
    flex-shrink: 0;
  }
  .close:hover {
    background: hsl(0 0% 98% / 0.14);
    color: var(--primary-foreground);
  }
</style>
