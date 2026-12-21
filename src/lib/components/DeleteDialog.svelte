<script>
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";

  let { open = false, busy = false, source = null, onclose, onconfirm } = $props();
</script>

<Dialog {open} title="移除订阅" size="sm" closable={!busy} onclose={onclose}>
  <p class="copy">
    移除「{source?.title}」及其内容记录。此订阅的收藏和稍后看记录也将移除。
  </p>
  <footer class="footer">
    <Button variant="outline" disabled={busy} onclick={() => onclose?.()}>
      保留订阅
    </Button>
    <Button variant="destructive" disabled={busy} onclick={() => onconfirm?.()}>
      {busy ? "正在移除" : "移除订阅"}
    </Button>
  </footer>
</Dialog>

<style>
  .copy {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.9;
    color: var(--muted-foreground);
  }
  .footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 24px;
  }
</style>
