<script>
  import { cleanGithubSummary, needsChineseSummary, translateGithubSummary } from '../github-summary.js';

  let { text = '', desktop = false, expanded = false, showEnglish = true, ontoggleenglish } = $props();
  let host = $state(null);
  let visible = $state(false);
  let translated = $state('');
  let loading = $state(false);
  let failed = $state(false);
  let retry = $state(0);
  const cleaned = $derived(cleanGithubSummary(text));
  const english = $derived(needsChineseSummary(cleaned));

  $effect(() => {
    if (!host) return;
    if (typeof IntersectionObserver === 'undefined') { visible = true; return; }
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      visible = true;
      observer.disconnect();
    }, { rootMargin: '160px' });
    observer.observe(host);
    return () => observer.disconnect();
  });

  $effect(() => {
    const source = cleaned;
    const ready = visible && desktop && english;
    retry;
    let cancelled = false;
    translated = '';
    failed = false;
    loading = ready;
    if (ready) {
      translateGithubSummary(source).then(value => {
        if (!cancelled) translated = value;
      }).catch(() => {
        if (!cancelled) failed = true;
      }).finally(() => {
        if (!cancelled) loading = false;
      });
    }
    return () => { cancelled = true; };
  });
</script>

<div class="github-summary" class:expanded bind:this={host}>
  {#if english}
    {#if translated}
      <p class="translated" lang="zh-CN">{translated}</p>
    {:else}
      <p class="original" title={cleaned} lang="en">{cleaned}</p>
      {#if loading}<span class="translation-status" role="status">正在翻译…</span>
      {:else if failed}<button class="retry-translation" onclick={() => retry++}>翻译暂不可用，点击重试</button>{/if}
    {/if}
  {:else}
    <p class="existing-summary">{cleaned}</p>
  {/if}
</div>

<style>
  .github-summary{min-width:0;margin-top:5px;font-size:14px;line-height:1.6}
  p{margin:0}
  .original{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;color:var(--muted-foreground)}
  .original.can-toggle{cursor:pointer}
  .original.can-toggle:hover{color:var(--foreground)}
  .translated{margin-top:3px;color:var(--translation-color, #45b989) !important}
  .translated,.existing-summary{overflow-wrap:anywhere;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .existing-summary{color:var(--hub-summary)}
  .expanded .translated,.expanded .existing-summary{display:block;-webkit-line-clamp:unset;line-clamp:unset;overflow:visible}
  .translation-status,.retry-translation{display:block;margin-top:3px;font-size:12px;color:var(--muted-foreground)}
  .retry-translation{padding:0;text-align:left;cursor:pointer}
  .retry-translation:hover{color:var(--hub-accent);text-decoration:underline}
</style>
