<script>
  import { tick } from "svelte";
  import { Search, RefreshCw, ArrowUpRight, LoaderCircle, AlertCircle, ExternalLink, Trash2, Rows3, Grid2X2, ChevronDown, RotateCcw, Video, Headphones, Star, Clock3, SlidersHorizontal, Languages } from 'lucide-svelte';
  import { command } from '../api.js';
  import { filterNews, groupNews } from '../news-layout.js';
  import InlineArticle from './InlineArticle.svelte';
  import GithubSummary from './GithubSummary.svelte';
  import BilingualTitle from './BilingualTitle.svelte';
  import { githubRepoSlug, isGithubEntry } from '../github-summary.js';
  let { heading='', entries=[], selectedId=null, loading=false, loadingMore=false, hasMore=false, error='', desktop=false, refreshing=false,
    activeSource=null, library={subscriptions:[],counts:{}}, hasSubscriptions=false, showTopicTabs=true, showCompactControls=true,
    feedMode=$bindable('all'), days=$bindable(0), order=$bindable('latest'), columns=$bindable('list'),
    showEnglish=$bindable(typeof localStorage!=='undefined' ? localStorage.getItem('mudu-show-english')!=='0' : true),
    search=$bindable(''), mediaType=$bindable(''), topic=$bindable(''), onsearch, onmedia, onselect, onread, onexternal, onsource, onrefresh, ondelete, ontogglelink, onloadmore, onretry, onadd } = $props();
  let searchOpen=$state(false);
  let optionsOpen=$state(false);
  let searchInput=$state(null);
  function toggleShowEnglish(){showEnglish=!showEnglish;try{localStorage.setItem('mudu-show-english',showEnglish?'1':'0');}catch{}}
  function openSearch(){searchOpen=true;tick().then(()=>searchInput?.focus());}
  function sourceName(entry){
    if(!entry.sourceTitle?.startsWith('NewsHub') || !entry.author)return entry.sourceTitle;
    const name=entry.author.match(/\((.+)\)/)?.[1] || entry.author;
    return name.includes('@')?entry.sourceTitle:name;
  }
  function clock(seconds){return seconds?new Date(seconds*1000).toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit'}):'';}
  function hostOf(url){try{return new URL(url).hostname.replace(/^www\./,'');}catch{return '';}}
  let shown=$state(40);
  let expanded=$state(new Set());
  function toggleArticle(id){
    const next=new Set(expanded);
    if(next.has(id))next.delete(id);else next.add(id);
    expanded=next;
  }
  let groups=$derived([...new Set(library.subscriptions.map(source=>source.folder || '我的订阅'))]);
  let sourceById=$derived(new Map(library.subscriptions.map(source=>[source.id,source])));
  let sources=$derived(library.subscriptions.filter(source=>!topic || (source.folder || '我的订阅')===topic));
  let selectedSourceIds=$derived(new Set(library.subscriptions.filter(source=>/^https:\/\/wqu\.guru\/feed\.xml(?:\?|$)/.test(source.url)).map(source=>source.id)));
  let isRankedSource=$derived(Boolean(activeSource && (activeSource.kind==='hackernews' || activeSource.kind==='newsnow' || (activeSource.kind==='github' && activeSource.url?.includes('/search/repositories')))));
  let baseFiltered=$derived(filterNews(feedMode==='selected'?entries.filter(entry=>selectedSourceIds.has(entry.subscriptionId)):entries,library.subscriptions,{topic,days:Number(days),order}));
  let allHn=$derived(baseFiltered.length>0 && baseFiltered.every(e=>sourceById.get(e.subscriptionId)?.kind==='hackernews'));
  let showRanked=$derived(order==='latest' && (isRankedSource || allHn));
  let filtered=$derived(showRanked
    ? [...baseFiltered].sort((a,b)=>(a.sourceRank??999999)-(b.sourceRank??999999) || b.publishedAt-a.publishedAt || a.id-b.id)
    : baseFiltered);
  let sections=$derived(showRanked
    ? (filtered.length ? [{ key: 'ranked', label: activeSource ? `${activeSource.title} · 榜单顺序` : `${topic || '榜单'} · 榜单顺序`, entries: filtered.slice(0, shown) }] : [])
    : groupNews(filtered.slice(0,shown)));
  let githubDailySource=$derived(sources.find(s=>/日榜|daily/i.test(s.title) || /\/daily\//i.test(s.url)) || null);
  let githubWeeklySource=$derived(sources.find(s=>/周榜|weekly/i.test(s.title) || /\/weekly\//i.test(s.url)) || null);
  let githubDualMode=$derived(topic.trim().toLowerCase()==='github' && !activeSource && columns==='grid' && Boolean(githubDailySource || githubWeeklySource));
  function rankSortGithub(list){
    if(order!=='latest') return list;
    return [...list].sort((a,b)=>(a.sourceRank??999999)-(b.sourceRank??999999) || b.publishedAt-a.publishedAt || b.id-a.id);
  }
  let githubDailyEntries=$derived(githubDualMode && githubDailySource
    ? rankSortGithub(filterNews(entries,library.subscriptions,{topic,sourceId:githubDailySource.id,days:Number(days),order,dedupe:true}))
    : []);
  let githubWeeklyEntries=$derived(githubDualMode && githubWeeklySource
    ? rankSortGithub(filterNews(entries,library.subscriptions,{topic,sourceId:githubWeeklySource.id,days:Number(days),order,dedupe:true}))
    : []);
  let failed=$derived(library.subscriptions.filter(source=>source.lastError));
  /** @type {Record<string, { map: Map<string, any>, maxAdded: number }>} */
  let githubMetricsByPeriod = $state({});
  let githubMetricsFetched = $state(false);
  let hasGithubEntries = $derived(
    topic.trim().toLowerCase() === 'github' ||
    entries.some(e => isGithubEntry(e, sourceById.get(e.subscriptionId)))
  );
  $effect(() => {
    if (!desktop || !hasGithubEntries || githubMetricsFetched) return;
    githubMetricsFetched = true;
    for (const period of ['daily', 'weekly', 'monthly']) {
      command('get_github_trending_metrics', { since: period })
        .then((list) => {
          if (!Array.isArray(list)) return;
          const map = new Map();
          let maxAdded = 1;
          for (const item of list) {
            if (item?.repo) map.set(item.repo, item);
            if (typeof item?.starsAdded === 'number' && item.starsAdded > maxAdded) {
              maxAdded = item.starsAdded;
            }
          }
          githubMetricsByPeriod = { ...githubMetricsByPeriod, [period]: { map, maxAdded } };
        })
        .catch(() => {});
    }
  });
  function formatCompactNumber(n) {
    if (typeof n !== 'number' || !Number.isFinite(n)) return '';
    if (n >= 10000) return `${(n / 1000).toFixed(1)}k`;
    if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
    return String(n);
  }
  function metricsFor(entry) {
    const slug = githubRepoSlug(entry?.url)?.toLowerCase();
    if (!slug) return null;
    const title = entry?.sourceTitle || '';
    const order = /月榜|monthly/i.test(title)
      ? ['monthly', 'daily', 'weekly']
      : /周榜|weekly/i.test(title)
        ? ['weekly', 'daily', 'monthly']
        : ['daily', 'weekly', 'monthly'];
    for (const period of order) {
      const bucket = githubMetricsByPeriod[period];
      const hit = bucket?.map?.get(slug);
      if (hit) return { metric: hit, maxAdded: bucket.maxAdded || 1, period };
    }
    return null;
  }
  $effect(()=>{search;mediaType;topic;days;order;feedMode;activeSource?.id;shown=40;});
  function changeTopic(value){topic=value;if(activeSource)onsource?.(null);}
  function reset(){topic='';days=0;order='latest';mediaType='';search='';feedMode='all';searchOpen=false;onsource?.(null);onsearch?.();}
</script>

{#snippet githubMetricsBar(entry)}
  {@const info = metricsFor(entry)}
  {#if info}
    {@const m = info.metric}
    {@const pct = m.starsAdded ? Math.max(8, Math.min(100, Math.round((m.starsAdded / info.maxAdded) * 100))) : 0}
    <div class="github-metrics-row">
      {#if m.starsAdded}
        <span class="gm-added" title={m.starsAddedLabel || ''}>
          +{m.starsAdded.toLocaleString()} {info.period === 'weekly' ? '本周' : info.period === 'monthly' ? '本月' : '今日'}
          <span class="gm-bar-track" aria-hidden="true"><span class="gm-bar-fill" style={`width:${pct}%`}></span></span>
        </span>
      {/if}
      {#if m.stars != null}
        <span class="gm-stat" title={`总 Stars: ${m.stars.toLocaleString()}`}>★ {formatCompactNumber(m.stars)}</span>
      {/if}
      {#if m.forks != null}
        <span class="gm-stat" title={`Forks: ${m.forks.toLocaleString()}`}>Fork {formatCompactNumber(m.forks)}</span>
      {/if}
      {#if m.language}
        <span class="gm-lang"><span class="gm-lang-dot" style={m.languageColor ? `background:${m.languageColor}` : ''}></span>{m.language}</span>
      {/if}
    </div>
  {/if}
{/snippet}
<section class="inbox" aria-label="资讯工作区">
  <div class="hub-scroll">
    {#if showTopicTabs}<nav class="topic-tabs" aria-label="资讯分类"><button class:active={!topic} aria-pressed={!topic} onclick={()=>changeTopic('')}>全部</button>{#each groups as group (group)}<button class:active={topic===group} aria-pressed={topic===group} title={group} onclick={()=>changeTopic(group)}>{group}</button>{/each}</nav>{/if}
    {#if showCompactControls}<div class="compact-controls">
      <section class="compact-toolbar" aria-label="信息筛选">
        <div class="feed-modes" role="group" aria-label="内容范围"><button class:chosen={feedMode==='all'} aria-pressed={feedMode==='all'} onclick={()=>feedMode='all'}>全部</button><button class:chosen={feedMode==='selected'} aria-pressed={feedMode==='selected'} title="仅显示 NewsHub 提供的精选订阅" onclick={()=>feedMode='selected'}>精选</button></div>
        <select class="pill-select category-select" aria-label="全部分类" value={topic} onchange={event=>changeTopic(event.currentTarget.value)}><option value="">全部分类</option>{#each groups as group}<option value={group}>{group}</option>{/each}</select>
        <select class="pill-select source-select" aria-label="信息来源" value={activeSource?.id || ''} onchange={event=>onsource?.(event.currentTarget.value?Number(event.currentTarget.value):null)}><option value="">信源 / 话题</option>{#each sources as source}<option value={source.id}>{source.lastError?'⚠ ':''}{source.title}</option>{/each}</select>
        <div class="toolbar-tools">
          <div class="compact-search" class:open={searchOpen || Boolean(search)}><button class="action-icon" title="搜索 · Ctrl K" aria-label="展开搜索" onclick={openSearch}><Search size={16}/></button><input id="search" bind:this={searchInput} aria-label="搜索内容" placeholder="搜索关键词" bind:value={search} tabindex={searchOpen?0:-1} onfocus={()=>searchOpen=true} onblur={()=>{if(!search)searchOpen=false;}} oninput={()=>onsearch?.()} onkeydown={event=>{if(event.key==='Escape'){search='';searchOpen=false;onsearch?.();event.currentTarget.blur();event.stopPropagation();}}}/></div>
          <button class="action-icon" class:active={optionsOpen || Number(days)>0 || Boolean(mediaType) || order!=='latest'} title="更多筛选与排序" aria-label="更多筛选与排序" aria-expanded={optionsOpen} onclick={()=>optionsOpen=!optionsOpen}><SlidersHorizontal size={16}/></button>
          <button class="action-icon" class:active={!showEnglish} title={showEnglish?'隐藏英文原文（仅看中文）':'显示英文原文（双语对照）'} aria-label={showEnglish?'隐藏英文原文':'显示英文原文'} aria-pressed={!showEnglish} onclick={toggleShowEnglish}><Languages size={15}/></button>
          <button class="action-icon" title={columns==='list'?'切换为双列':'切换为列表'} aria-label={columns==='list'?'双列排列':'列表排列'} onclick={()=>columns=columns==='list'?'grid':'list'}>{#if columns==='list'}<Grid2X2 size={15}/>{:else}<Rows3 size={15}/>{/if}</button>
          <button class="action-icon" title={refreshing?'正在检查更新':'检查更新'} aria-label="检查更新" disabled={!desktop || refreshing} onclick={()=>onrefresh?.()}><RefreshCw size={16} class={refreshing?'spin':''}/></button>
          <button class="action-icon" title="重置筛选" aria-label="重置筛选" onclick={reset}><RotateCcw size={15}/></button>
        </div>
      </section>
      {#if optionsOpen}<section class="filter-popover" aria-label="更多筛选">
        <label>发布时间<select aria-label="发布时间" bind:value={days}><option value={0}>不限时间</option><option value={1}>最近 24 小时</option><option value={3}>最近 3 天</option><option value={7}>最近一周</option><option value={30}>最近一个月</option></select></label>
        <label>内容类型<select aria-label="内容类型" bind:value={mediaType} onchange={()=>onmedia?.()}><option value="">全部类型</option><option value="article">文章</option><option value="video">视频</option><option value="audio">音频</option></select></label>
        <label>排序方式<select aria-label="排序方式" bind:value={order}><option value="latest">最新发布</option><option value="oldest">最早发布</option><option value="source">按来源排列</option></select></label>
        <div class="filter-status">{filtered.length} 条内容 · {library.subscriptions.length} 个来源</div>
        {#if activeSource}<div class="source-tools"><span>{activeSource.title}</span><button class="action-icon" title="切换阅读方式" aria-label="切换阅读方式" onclick={()=>ontogglelink?.()}><ExternalLink size={15}/></button><button class="action-icon" title="移除此订阅" aria-label="移除此订阅" onclick={()=>ondelete?.(activeSource)}><Trash2 size={15}/></button></div>{/if}
        {#if failed.length}<div class="filter-failures"><span>{failed.length} 个来源更新异常</span>{#each failed as source}<button title={source.lastError} onclick={()=>{topic='';onsource?.(source.id);optionsOpen=false;}}>{source.title}<ArrowUpRight size={12}/></button>{/each}</div>{/if}
      </section>{/if}
    </div>{/if}
    {#if error}<div class="hub-alert" role="alert"><AlertCircle size={15}/>{error}<button onclick={()=>onretry?.()}>重试</button></div>{/if}
    <div class="content-layout">
      <main class="news-stream">

        {#if loading && !entries.length}<div class="empty"><LoaderCircle size={23} class="spin"/><h3>正在整理你的信息流</h3></div>{/if}
        {#if githubDualMode}
          <div class="github-dual-board">
            <section class="github-col" aria-label="GitHub 日榜">
              <div class="date-heading"><span>{githubDailySource?.title || 'GitHub Trending · 日榜'}</span><span class="github-board-tag">网页热度 · 非官方 API</span><small>{githubDailyEntries.length} 条</small></div>
              <div class="article-grid">
                {#each githubDailyEntries.slice(0, shown) as entry, idx (entry.id)}
                  {@const githubSummary = Boolean(entry.summary) && isGithubEntry(entry,sourceById.get(entry.subscriptionId))}
                  {@const repoSlug = githubRepoSlug(entry.url)}
                  {@const expandLabel = expanded.has(entry.id) ? (githubSummary ? '收起简介' : '收起正文') : (githubSummary ? '展开简介' : '展开正文')}
                  {@const host = hostOf(entry.url)}
                  <article class="news-item" class:selected={selectedId===entry.id} class:is-read={entry.read} class:expanded={expanded.has(entry.id)}>
                    <div class="article-title-row">
                      <button class="article-link" onclick={()=>(onread || onselect)?.(entry)}>
                        <h3><span class="title-rank">{(entry.sourceRank ?? idx) + 1}.</span><BilingualTitle text={entry.title} {desktop} inline {showEnglish} translate={false}/>{#if host}<span class="title-host">({host})</span>{/if}</h3>
                      </button>
                      <button class="action-icon article-expand" class:github-expand={githubSummary} class:open={expanded.has(entry.id)} title={expandLabel} aria-label={expandLabel} aria-expanded={expanded.has(entry.id)} aria-controls={`inline-article-d-${entry.id}`} onclick={()=>toggleArticle(entry.id)}><ChevronDown size={15}/></button>
                    </div>
                    <div class="entry-subline">
                      <span class="entry-meta">
                        {#if entry.author}<span>by {entry.author}</span><span class="meta-dot">·</span>{/if}
                        {#if entry.publishedAt}<time>{clock(entry.publishedAt)}</time><span class="meta-dot">·</span>{/if}
                        <span class="entry-source">{sourceName(entry)}</span>
                        {#if repoSlug}<span class="meta-dot">·</span><button class="github-insight-link" title="查看 Star 增长曲线（甄别刷榜）" onclick={() => onexternal?.(`https://star-history.com/#${repoSlug}`)}>Star 曲线</button><span class="meta-dot">·</span><button class="github-insight-link" title="在 OSS Insight 查看事件流分析" onclick={() => onexternal?.(`https://ossinsight.io/analyze/${repoSlug}`)}>OSS Insight</button>{/if}
                      </span>
                    </div>
                    {@render githubMetricsBar(entry)}
                    {#if githubSummary || expanded.has(entry.id)}
                      <div id={`inline-article-d-${entry.id}`}>
                        {#if githubSummary}<GithubSummary text={entry.summary} {desktop} expanded={expanded.has(entry.id)} {showEnglish} ontoggleenglish={toggleShowEnglish}/>
                        {:else if expanded.has(entry.id)}<InlineArticle {entry} onopen={onread || onselect} {onexternal}/>
                        {/if}
                      </div>
                    {/if}
                  </article>
                {/each}
              </div>
            </section>
            <section class="github-col" aria-label="GitHub 周榜">
              <div class="date-heading"><span>{githubWeeklySource?.title || 'GitHub Trending · 周榜'}</span><span class="github-board-tag">网页热度 · 非官方 API</span><small>{githubWeeklyEntries.length} 条</small></div>
              <div class="article-grid">
                {#each githubWeeklyEntries.slice(0, shown) as entry, idx (entry.id)}
                  {@const githubSummary = Boolean(entry.summary) && isGithubEntry(entry,sourceById.get(entry.subscriptionId))}
                  {@const repoSlug = githubRepoSlug(entry.url)}
                  {@const expandLabel = expanded.has(entry.id) ? (githubSummary ? '收起简介' : '收起正文') : (githubSummary ? '展开简介' : '展开正文')}
                  {@const host = hostOf(entry.url)}
                  <article class="news-item" class:selected={selectedId===entry.id} class:is-read={entry.read} class:expanded={expanded.has(entry.id)}>
                    <div class="article-title-row">
                      <button class="article-link" onclick={()=>(onread || onselect)?.(entry)}>
                        <h3><span class="title-rank">{(entry.sourceRank ?? idx) + 1}.</span><BilingualTitle text={entry.title} {desktop} inline {showEnglish} translate={false}/>{#if host}<span class="title-host">({host})</span>{/if}</h3>
                      </button>
                      <button class="action-icon article-expand" class:github-expand={githubSummary} class:open={expanded.has(entry.id)} title={expandLabel} aria-label={expandLabel} aria-expanded={expanded.has(entry.id)} aria-controls={`inline-article-w-${entry.id}`} onclick={()=>toggleArticle(entry.id)}><ChevronDown size={15}/></button>
                    </div>
                    <div class="entry-subline">
                      <span class="entry-meta">
                        {#if entry.author}<span>by {entry.author}</span><span class="meta-dot">·</span>{/if}
                        {#if entry.publishedAt}<time>{clock(entry.publishedAt)}</time><span class="meta-dot">·</span>{/if}
                        <span class="entry-source">{sourceName(entry)}</span>
                        {#if repoSlug}<span class="meta-dot">·</span><button class="github-insight-link" title="查看 Star 增长曲线（甄别刷榜）" onclick={() => onexternal?.(`https://star-history.com/#${repoSlug}`)}>Star 曲线</button><span class="meta-dot">·</span><button class="github-insight-link" title="在 OSS Insight 查看事件流分析" onclick={() => onexternal?.(`https://ossinsight.io/analyze/${repoSlug}`)}>OSS Insight</button>{/if}
                      </span>
                    </div>
                    {@render githubMetricsBar(entry)}
                    {#if githubSummary || expanded.has(entry.id)}
                      <div id={`inline-article-w-${entry.id}`}>
                        {#if githubSummary}<GithubSummary text={entry.summary} {desktop} expanded={expanded.has(entry.id)} {showEnglish} ontoggleenglish={toggleShowEnglish}/>
                        {:else if expanded.has(entry.id)}<InlineArticle {entry} onopen={onread || onselect} {onexternal}/>
                        {/if}
                      </div>
                    {/if}
                  </article>
                {/each}
              </div>
            </section>
          </div>
        {:else}
        {#each sections as section (section.key)}
          <details class="date-section" aria-label={section.label} open><summary class="date-heading"><span>{section.label.replace(/^\d+年/,'')}</span><small>{section.entries.length} 条</small><span class="date-toggle" title="展开或收起当天内容"><ChevronDown size={16} /></span></summary><div class="article-grid" class:two-columns={columns==='grid'}>
            {#each section.entries as entry (entry.id)}
              {@const githubSummary = Boolean(entry.summary) && isGithubEntry(entry,sourceById.get(entry.subscriptionId))}
              {@const expandLabel = expanded.has(entry.id) ? (githubSummary ? '收起简介' : '收起正文') : (githubSummary ? '展开简介' : '展开正文')}
              {@const host = hostOf(entry.url)}
              <article class="news-item" class:selected={selectedId===entry.id} class:is-read={entry.read} class:expanded={expanded.has(entry.id)}>
                <div class="article-title-row">
                  <button class="article-link" onclick={()=>(onread || onselect)?.(entry)}>
                    <h3>{#if showRanked && entry.sourceRank!=null}<span class="title-rank">{entry.sourceRank+1}.</span>{/if}<BilingualTitle text={entry.title} {desktop} inline {showEnglish} translate={!githubSummary}/>{#if host}<span class="title-host">({host})</span>{/if}</h3>
                  </button>
                  <button class="action-icon article-expand" class:github-expand={githubSummary} class:open={expanded.has(entry.id)} title={expandLabel} aria-label={expandLabel} aria-expanded={expanded.has(entry.id)} aria-controls={`inline-article-${entry.id}`} onclick={()=>toggleArticle(entry.id)}><ChevronDown size={15}/></button>
                </div>
                <div class="entry-subline">
                  <span class="entry-meta">
                    {#if entry.summary && !githubSummary}<span class="inline-summary">{entry.summary}</span><span class="meta-dot">·</span>{/if}
                    {#if entry.author}<span>by {entry.author}</span><span class="meta-dot">·</span>{/if}
                    {#if entry.publishedAt}<time>{clock(entry.publishedAt)}</time><span class="meta-dot">·</span>{/if}
                    <span class="entry-source">{sourceName(entry)}</span>
                    {#if entry.kind==='video'}<span class="entry-mark" title="视频" aria-label="视频" role="img"><Video size={11}/></span>{:else if entry.kind==='audio'}<span class="entry-mark" title="音频" aria-label="音频" role="img"><Headphones size={11}/></span>{/if}
                    {#if entry.starred}<span class="entry-mark" title="已收藏" aria-label="已收藏" role="img"><Star size={11} fill="currentColor"/></span>{/if}
                    {#if entry.later}<span class="entry-mark" title="稍后阅读" aria-label="稍后阅读" role="img"><Clock3 size={11}/></span>{/if}
                    {#if githubRepoSlug(entry.url)}
                      {@const repoSlug = githubRepoSlug(entry.url)}
                      <span class="meta-dot">·</span><button class="github-insight-link" title="查看 Star 增长曲线（甄别刷榜）" onclick={() => onexternal?.(`https://star-history.com/#${repoSlug}`)}>Star 曲线</button>
                      <span class="meta-dot">·</span><button class="github-insight-link" title="在 OSS Insight 查看事件流分析" onclick={() => onexternal?.(`https://ossinsight.io/analyze/${repoSlug}`)}>OSS Insight</button>
                    {/if}
                  </span>
                </div>
                {@render githubMetricsBar(entry)}
                {#if githubSummary || expanded.has(entry.id)}
                  <div id={`inline-article-${entry.id}`}>
                    {#if githubSummary}<GithubSummary text={entry.summary} {desktop} expanded={expanded.has(entry.id)} {showEnglish} ontoggleenglish={toggleShowEnglish}/>
                    {:else if expanded.has(entry.id)}<InlineArticle {entry} onopen={onread || onselect} {onexternal}/>
                    {/if}
                  </div>
                {/if}
              </article>
            {/each}
          </div></details>
        {/each}
        {/if}
        {#if !loading && !filtered.length}<div class="empty"><Search size={25}/><h3>{hasSubscriptions?'没有符合筛选条件的内容':'从一个喜欢的来源开始'}</h3><p>{hasSubscriptions?'换个关键词，或放宽筛选条件。':'添加订阅后，更新会出现在这里。'}</p><button onclick={hasSubscriptions?reset:()=>onadd?.()}>{hasSubscriptions?'清除筛选':'添加订阅'}</button></div>{/if}
        {#if shown<filtered.length}<button class="load-more action-icon" title={`再加载 40 条，还有 ${filtered.length-shown} 条`} aria-label="加载更多内容" onclick={()=>shown+=40}><ChevronDown size={18}/></button>{:else if hasMore}<button class="load-more" disabled={loadingMore} onclick={()=>onloadmore?.()}>{loadingMore?'正在加载…':'加载更多'}</button>{:else if filtered.length}<div class="stream-end">以上是当前筛选下的全部内容</div>{/if}
      </main>

    </div>
  </div>
</section>

<style>
  .hub-scroll{flex:1;min-height:0;height:100%;overflow-y:auto;padding:0 clamp(16px,2.5vw,32px) 20px}
  .topic-tabs,.compact-controls,.content-layout,.hub-alert{max-width:1120px;margin-left:auto;margin-right:auto}
  :global(.app-shell.has-reader) .hub-scroll{padding:0 12px 16px}
  :global(.app-shell.has-reader) .topic-tabs,:global(.app-shell.has-reader) .compact-controls,:global(.app-shell.has-reader) .content-layout,:global(.app-shell.has-reader) .hub-alert{max-width:100%}
  .topic-tabs{display:flex;align-items:center;gap:22px;height:40px;border-bottom:1px solid var(--border);overflow-x:auto}
  .topic-tabs button{position:relative;flex:none;align-self:stretch;padding:0 2px;font-size:13px;font-weight:500;color:var(--muted-foreground);white-space:nowrap}
  .topic-tabs button.active{color:var(--foreground)}
  .topic-tabs button.active::after{content:"";position:absolute;height:3px;bottom:0;left:3px;right:3px;background:var(--hub-accent);border-radius:3px 3px 0 0}
  .compact-controls{position:relative}
  .compact-toolbar{display:flex;align-items:center;gap:8px;height:52px;white-space:nowrap}
  .feed-modes{display:flex;align-items:center;gap:10px;margin-right:6px}
  .feed-modes button{padding:5px 0;font-size:13px;color:var(--muted-foreground)}
  .feed-modes button.chosen{color:var(--foreground);font-weight:600}
  .pill-select{height:34px;min-width:0;border:1px solid var(--border);border-radius:20px;background:var(--background);padding:0 10px;font-size:13px;color:var(--foreground);cursor:pointer;text-overflow:ellipsis}
  .category-select{width:112px}.source-select{width:138px}
  .toolbar-tools{display:flex;align-items:center;gap:2px;margin-left:auto}
  .compact-search{display:flex;align-items:center;border-radius:6px;min-width:34px}
  .compact-search input{box-sizing:content-box;width:0;opacity:0;padding:0;border:0;outline:none;background:transparent;color:var(--foreground);font:inherit;font-size:13px;height:30px;min-width:0}
  .compact-search.open{border:1px solid var(--border)}
  .compact-search.open input{width:150px;opacity:1;padding-right:8px}
  .filter-popover{position:absolute;right:0;top:60px;z-index:15;width:290px;padding:16px;background:var(--card);border:1px solid var(--border);border-radius:9px;box-shadow:0 8px 28px #0002}
  .filter-popover label{display:flex;align-items:center;justify-content:space-between;gap:12px;font-size:13px;margin-bottom:12px}
  .filter-popover select{width:152px;height:32px;background:var(--background);color:var(--foreground);border:1px solid var(--border);border-radius:5px;padding:0 7px;font:inherit}
  .filter-status{font-size:12px;color:var(--muted-foreground);border-top:1px solid var(--border);padding-top:12px}
  .source-tools{display:flex;align-items:center;gap:5px;margin-top:10px;font-size:12px}.source-tools>span{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis}
  .filter-failures{display:grid;gap:7px;margin-top:12px;padding-top:12px;border-top:1px solid var(--border);font-size:12px;color:var(--muted-foreground)}
  .filter-failures button{display:flex;justify-content:space-between;align-items:center;gap:6px;text-align:left;font-size:12px;padding:3px 0}
  .content-layout{display:block}.news-stream{min-width:0}
  .date-section+.date-section{margin-top:20px}
  .date-heading{display:flex;align-items:center;gap:9px;min-height:37px;box-sizing:border-box;padding:7px 14px;border:1px solid var(--border);background:var(--hub-soft);font-size:13px;cursor:pointer;list-style:none;user-select:none}
  .date-heading::-webkit-details-marker{display:none}
  .date-heading:hover{background:var(--accent)}.date-heading:focus-visible{outline:2px solid var(--ring);outline-offset:2px}
  .date-heading>span:first-child{font-weight:600}.date-heading small{font-size:11px;color:var(--muted-foreground)}
  .date-toggle{display:flex;align-items:center;margin-left:auto;color:var(--muted-foreground)}
  .date-toggle :global(svg){transform:rotate(-90deg)}.date-section[open] .date-toggle :global(svg){transform:none}
  .news-item{position:relative;padding:6px 12px;border-bottom:1px solid color-mix(in srgb,var(--border) 55%,transparent);font-family:Verdana,"Microsoft YaHei UI","PingFang SC",sans-serif}
  .news-item.selected{background:var(--hub-tint)}
  .entry-subline{margin-top:2px;padding-right:26px}
  .entry-meta{display:flex;align-items:center;gap:6px;font-size:11.5px;line-height:1.4;color:#828282;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .inline-summary{overflow:hidden;text-overflow:ellipsis;max-width:56ch}
  .entry-meta time{font-size:11px;letter-spacing:.2px;font-variant-numeric:tabular-nums;flex:none}
  .entry-source{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-weight:400}
  .meta-dot{opacity:.55}.entry-mark{display:inline-flex;align-items:center;flex:none}
  .article-title-row{display:flex;align-items:center;gap:8px}
  .article-link{flex:1;min-width:0;padding:0;text-align:left}
  .article-link h3{display:block;font-size:13.5px;line-height:1.45;font-weight:400;color:#d4d4d4;margin:0}
  .title-rank{margin-right:6px;color:#828282;font-variant-numeric:tabular-nums}
  .title-host{margin-left:6px;font-size:12px;font-weight:400;color:#828282}
  .article-link:hover h3{color:var(--hub-accent)}
  .article-title-row .article-expand{flex:none;width:22px;height:22px;color:var(--muted-foreground)}
  .article-expand :global(svg){width:13px;height:13px;transform:rotate(-90deg)}.article-expand.open :global(svg){transform:none}
  .article-expand.github-expand :global(svg){transform:none}.article-expand.github-expand.open :global(svg){transform:rotate(180deg)}
  .entry-meta{padding-right:24px}
  .summary{font-size:14px;line-height:1.6;color:var(--hub-summary);margin:5px 0 0;display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
  .article-grid.two-columns{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:0 18px}
  .github-dual-board{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:18px;align-items:start}
  .github-col{min-width:0}
  .github-board-tag{font-size:11px;padding:1px 6px;border-radius:4px;background:var(--muted);color:var(--muted-foreground);font-weight:400}
  .github-insight-link{padding:0;font-size:inherit;color:var(--muted-foreground);text-decoration:underline;text-underline-offset:2px}
  .github-insight-link:hover{color:var(--hub-accent)}
  .github-metrics-row{display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin-top:4px;font-size:11.5px;color:var(--muted-foreground);font-variant-numeric:tabular-nums}
  .gm-added{display:inline-flex;align-items:center;gap:6px;padding:1px 7px;border-radius:999px;background:color-mix(in srgb,#f59e0b 12%,transparent);color:#f59e0b;font-weight:500}
  .gm-bar-track{display:inline-block;width:44px;height:4px;border-radius:999px;background:color-mix(in srgb,#f59e0b 22%,transparent);overflow:hidden}
  .gm-bar-fill{display:block;height:100%;border-radius:999px;background:#f59e0b}
  .gm-stat{color:var(--muted-foreground)}
  .gm-lang{display:inline-flex;align-items:center;gap:4px;color:var(--muted-foreground)}
  .gm-lang-dot{width:7px;height:7px;border-radius:999px;background:var(--muted-foreground);display:inline-block}
  .hub-alert{display:flex;align-items:center;gap:8px;font-size:13px;padding:8px 0;color:var(--destructive)}.hub-alert button{margin-left:auto;text-decoration:underline}
  .empty{text-align:center;padding:55px 20px;color:var(--muted-foreground)}.empty :global(svg){margin:auto}.empty h3{font-size:16px;color:var(--foreground);font-weight:500}.empty p{font-size:13px}.empty button{border:1px solid var(--border);padding:9px 15px;margin-top:12px;border-radius:6px;font-size:13px}
  .load-more{display:flex;margin:18px auto}.stream-end{text-align:center;font-size:12px;color:var(--muted-foreground);padding:22px}
  @media(max-width:1100px){.hub-scroll{padding:0 24px 24px}.compact-toolbar{gap:6px}.compact-search.open input{width:110px}.source-select{width:120px}.category-select{width:100px}}
  @media(max-width:800px){.hub-scroll{padding:0 16px 20px}.topic-tabs{gap:19px}.compact-toolbar{gap:4px}.feed-modes{gap:7px;margin-right:2px}.source-select{width:108px}.category-select{width:90px}.toolbar-tools{gap:0}.toolbar-tools :global(button.action-icon){width:28px}.compact-search.open{position:absolute;left:0;right:0;background:var(--background);z-index:2}.compact-search.open input{width:auto;flex:1}.article-grid.two-columns{grid-template-columns:1fr}}
</style>
