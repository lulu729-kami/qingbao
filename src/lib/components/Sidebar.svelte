<script>
  import { Plus, RefreshCw, Settings2 } from 'lucide-svelte';
  let { views = [], activeView = 'all', subscriptionId = null, library, desktop = false,
    refreshing = false, onselect, onadd, onrefresh, onsettings } = $props();
</script>
<aside class="sidebar">
  <div class="nav-label">阅读空间</div>
  <nav aria-label="内容视图">
    {#each views as view (view.id)}
      <button class="nav-item" class:active={activeView === view.id && !subscriptionId} aria-current={activeView === view.id && !subscriptionId ? 'page' : undefined} onclick={() => onselect?.(view.id, null)}>
        <view.icon size={17} /><span>{view.label}</span><small>{library.counts[view.id] || ''}</small>
      </button>
    {/each}
  </nav>
  <div class="sidebar-bottom">
    <div class="bottom-tools"><button class="action-icon add-source" title="添加订阅" aria-label="添加订阅" onclick={() => onadd?.()}><Plus size={18}/></button><button class="action-icon" title={refreshing?'正在刷新订阅':'刷新全部订阅'} aria-label="刷新全部订阅" disabled={!desktop || refreshing} onclick={() => onrefresh?.()}><RefreshCw size={17} class={refreshing?'spin':''}/></button><button class="action-icon" title="设置与数据" aria-label="设置与数据" onclick={() => onsettings?.()}><Settings2 size={17}/></button></div>
  </div>
</aside>
<style>
  small{font-size:12px;color:var(--muted-foreground)}.nav-label{font-size:12px;color:var(--muted-foreground);padding:0 12px 10px;letter-spacing:0}nav{display:grid;gap:4px}.nav-item{position:relative;display:flex;align-items:center;gap:10px;text-align:left;padding:10px 12px 10px 14px;border-radius:8px;color:var(--muted-foreground);font-size:14.5px;line-height:1.45;transition:background-color var(--motion-duration-fast) var(--motion-ease),color var(--motion-duration-fast) var(--motion-ease),transform var(--motion-duration-fast) var(--motion-ease)}.nav-item::before{content:"";position:absolute;left:4px;top:50%;width:3px;height:0;border-radius:99px;background:var(--hub-accent);transform:translateY(-50%);opacity:0;transition:height var(--motion-duration-enter) var(--motion-ease),opacity var(--motion-duration-fast) var(--motion-ease)}.nav-item span{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.nav-item.active{background:var(--hub-tint);color:var(--hub-accent);font-weight:600}.nav-item.active::before{height:16px;opacity:1}.nav-item:hover{background:var(--accent);color:var(--foreground)}.nav-item.active:hover{background:var(--hub-tint);color:var(--hub-accent)}.nav-item:active{transform:scale(0.98)}.sidebar-bottom{margin-top:auto;padding:16px 2px 0}.bottom-tools{display:flex;justify-content:space-between;align-items:center;gap:8px}.bottom-tools button{display:flex;align-items:center;justify-content:center;padding:7px;color:var(--muted-foreground);font-size:13px}.bottom-tools .action-icon{width:36px;height:36px;padding:0;transition:background-color var(--motion-duration-fast) var(--motion-ease),color var(--motion-duration-fast) var(--motion-ease),transform var(--motion-duration-fast) var(--motion-ease)}.bottom-tools .action-icon:active:not(:disabled){transform:scale(0.92)}
</style>
