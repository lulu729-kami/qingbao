<script>
  import { desktop as defaultDesktop } from '../api.js';
  import { needsChineseSummary, translateGithubSummary } from '../github-summary.js';

  let { text = '', desktop = defaultDesktop, inline = false, showEnglish = true, translate = true } = $props();
  let host = $state(null);
  let visible = $state(false);
  let translated = $state('');
  const english = $derived(translate && needsChineseSummary(text));

  $effect(() => {
    if (!host) return;
    if (typeof IntersectionObserver === 'undefined') {
      visible = true;
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        visible = true;
        observer.disconnect();
      },
      { rootMargin: '200px' },
    );
    observer.observe(host);
    return () => observer.disconnect();
  });

  $effect(() => {
    const source = text;
    const ready = visible && desktop && english;
    let cancelled = false;
    translated = '';
    if (ready) {
      translateGithubSummary(source)
        .then((value) => {
          if (!cancelled) translated = value;
        })
        .catch(() => {});
    }
    return () => {
      cancelled = true;
    };
  });
</script>

<span class="bilingual-title" class:is-inline={inline} class:has-translation={Boolean(english && translated)} bind:this={host}>
  {#if !(english && translated && !showEnglish)}
    <span class="title-main" title={text}>{text}</span>
  {/if}
  {#if english && translated}
    <span class="title-sub" class:only-zh={!showEnglish} lang="zh-CN">{translated}</span>
  {/if}
</span>

<style>
  .bilingual-title {
    display: inline-flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .bilingual-title.is-inline {
    display: inline;
  }
  .title-main {
    display: block;
    font-weight: 600;
    color: var(--foreground);
  }
  .bilingual-title:not(.is-inline).has-translation .title-main {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .bilingual-title.is-inline .title-main {
    display: inline;
    font-weight: 400;
    color: color-mix(in srgb, var(--foreground) 85%, var(--muted-foreground));
  }
  .bilingual-title.is-inline.has-translation .title-main {
    display: inline-block;
    max-width: min(40ch, 52%);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    vertical-align: bottom;
  }
  :global(.dark) .bilingual-title.is-inline .title-main {
    color: #d4d4d4;
  }
  .title-sub {
    display: block;
    font-size: 0.875em;
    font-weight: 500;
    line-height: 1.5;
    color: var(--translation-color, #45b989) !important;
    opacity: 1;
  }
  .bilingual-title.is-inline .title-sub {
    display: inline;
    margin-left: 8px;
    font-size: 1em;
    font-weight: 400;
    color: var(--translation-color, #45b989) !important;
    opacity: 1;
  }
  .bilingual-title.is-inline .title-sub.only-zh {
    margin-left: 0;
    color: var(--translation-color, #45b989) !important;
  }
  .title-sub.only-zh {
    font-size: 1em;
    font-weight: 500;
    color: var(--translation-color, #45b989) !important;
    opacity: 1;
  }
</style>
