<script>
  import { X } from "lucide-svelte";
  import { cn } from "../../utils.js";

  let {
    open = false,
    title = "",
    size = "md", // "md" 460px | "sm" 400px
    closable = true,
    class: className = "",
    onclose,
    children,
  } = $props();

  /** 焦点圈定：打开时聚焦第一个控件，Tab 循环，关闭后还原焦点 */
  function focusDialog(node) {
    const previous = document.activeElement;
    queueMicrotask(() => node.querySelector("input, button")?.focus());
    function trapFocus(event) {
      if (event.key !== "Tab") return;
      const items = [
        ...node.querySelectorAll(
          'button:not(:disabled), input:not(:disabled), [tabindex="0"]',
        ),
      ];
      const first = items[0];
      const last = items[items.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last?.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first?.focus();
      }
    }
    node.addEventListener("keydown", trapFocus);
    return {
      destroy() {
        node.removeEventListener("keydown", trapFocus);
        if (previous instanceof HTMLElement) previous.focus();
      },
    };
  }

  function backdropClick(event) {
    if (event.target === event.currentTarget && closable) onclose?.();
  }
</script>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="backdrop" role="presentation" onclick={backdropClick}>
    <div
      class={cn("dialog", className)}
      class:sm={size === "sm"}
      class:lg={size === "lg"}
      role="dialog"
      aria-modal="true"
      aria-label={title}
      use:focusDialog
    >
      <header class="dialog-header">
        <h2>{title}</h2>
        {#if closable}
          <button class="close" title="关闭" onclick={() => onclose?.()}>
            <X size={18} />
          </button>
        {/if}
      </header>
      <div class="dialog-body">
        {@render children?.()}
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    place-items: center;
    padding: 28px;
    background: hsl(240 10% 3.9% / 0.45);
    backdrop-filter: blur(2px);
    animation: backdropIn 0.18s ease;
  }
  .dialog {
    width: 460px;
    max-width: 100%;
    max-height: calc(100vh - 56px);
    overflow: auto;
    padding: 24px 26px;
    background: var(--background);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: 0 24px 70px hsl(240 10% 3.9% / 0.18);
    animation: dialogIn 0.22s cubic-bezier(0.22, 1, 0.36, 1);
  }
  .dialog.sm {
    width: 400px;
  }
  .dialog.lg {
    width: 560px;
  }
  @keyframes backdropIn {
    from { opacity: 0; }
    to { opacity: 1; }
  }
  @keyframes dialogIn {
    from { opacity: 0; transform: translateY(8px) scale(0.975); }
    to { opacity: 1; transform: translateY(0) scale(1); }
  }
  .dialog-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    margin-bottom: 20px;
  }
  .dialog-header h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    letter-spacing: 0.2px;
    color: var(--foreground);
  }
  .close {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    color: var(--muted-foreground);
  }
  .close:hover {
    background: var(--accent);
    color: var(--foreground);
  }
  .dialog-body {
    font-size: 13px;
  }
</style>
