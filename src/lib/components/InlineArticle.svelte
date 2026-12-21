<script>
  import { onMount, tick } from 'svelte';
  import { Languages, LoaderCircle, ExternalLink } from 'lucide-svelte';
  import { command, errorMessage } from '../api.js';
  import { hasEnglishParagraphs, translateElement, restoreTranslations } from '../translate.js';
  import { enhanceJuyaNavigation, handleArticleLink } from '../article-navigation.js';
  let { entry, onopen, onexternal } = $props();
  let full=$state(null), error=$state(''), loading=$state(true);
  let body=$state(null), translation=$state('off'), translationError=$state('');
  let controller;
  let disposed=false;
  let token=0;
  let fetchedId=null;
  onMount(()=>{
    const id=entry.id;
    fetchedId=id;
    command('get_entry',{id}).then(value=>{if(!disposed&&fetchedId===id) full=value;})
      .catch(cause=>{if(!disposed)error=errorMessage(cause);})
      .finally(()=>{if(!disposed)loading=false;});
    return ()=>{disposed=true;token++;controller?.abort();restoreTranslations(body);};
  });
  $effect(()=>{
    const node=body, article=full;
    if(!node||!article)return;
    let cancelled=false;
    enhanceJuyaNavigation(node,article.url);
    tick().then(()=>{if(!cancelled&&hasEnglishParagraphs(node))toggleTranslation();});
    return ()=>{cancelled=true;};
  });
  async function toggleTranslation(){
    if(translation==='loading')return;
    translationError='';
    if(translation==='on'){restoreTranslations(body);translation='off';return;}
    const current=++token;
    controller=new AbortController();translation='loading';
    try{
      const result=await translateElement(body,{signal:controller.signal});
      if(disposed||current!==token)return;
      translation=result.translated?'on':'off';
      if(result.failed)translationError=errorMessage(result.error || '部分段落翻译失败，请重试');
    }catch(cause){if(!disposed&&current===token){translation='off';translationError=errorMessage(cause);}}
  }
  function retryTranslation(){restoreTranslations(body);translation='off';toggleTranslation();}
</script>
<div class="inline-reading">
  {#if loading}<div class="inline-status" role="status"><LoaderCircle size={14} class="spin"/>正在加载正文</div>
  {:else if error}<div class="inline-status" role="alert">{error}<button onclick={()=>onopen?.(entry)}>打开阅读面板</button></div>
  {:else if full}
    <div class="inline-tools"><button class="action-icon" class:active={translation==='on'} title={translation==='loading'?'正在逐段翻译':translation==='on'?'关闭双语翻译':'开启双语翻译'} aria-label="双语翻译" aria-pressed={translation==='on'} onclick={toggleTranslation} disabled={translation==='loading'}>{#if translation==='loading'}<LoaderCircle size={16} class="spin"/>{:else}<Languages size={16}/>{/if}</button><button class="action-icon" title="打开原文" aria-label="打开原文" onclick={()=>onexternal?.(full.url)}><ExternalLink size={16}/></button></div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="article-body inline-body" bind:this={body} onclick={event=>handleArticleLink(event,body,full.url,onexternal)}>{@html full.contentHtml || '<p>该订阅未提供正文，可打开原文阅读。</p>'}</div>
    {#if translationError}<div class="inline-status" role="status">{translationError}<button onclick={retryTranslation}>重试翻译</button></div>{/if}
  {/if}
</div>
<style>
  .inline-reading{padding-top:10px}.inline-status{display:flex;align-items:center;gap:8px;font-size:13px;color:var(--muted-foreground);padding:12px 0;line-height:1.7}.inline-status button{color:var(--hub-accent);text-decoration:underline}.inline-tools{display:flex;align-items:center;justify-content:flex-end;gap:18px;margin:0 0 16px}.inline-tools button{display:flex;align-items:center;gap:6px;font-size:12px;color:var(--muted-foreground)}.inline-body{margin:0;font-size:15px;line-height:1.85;color:var(--hub-summary);overflow-wrap:anywhere}.inline-body :global(p){margin:0 0 1em}.inline-reading :global(.tf-translation){color:var(--translation-color);margin-top:-.45em;margin-bottom:1.5em;padding-left:12px;border-left:2px solid color-mix(in srgb,var(--translation-color) 35%,transparent)}.inline-body :global(h1),.inline-body :global(h2){font-size:19px;margin:1.3em 0 .6em}.inline-body :global(h3){font-size:17px;margin:1.1em 0 .5em}.inline-body :global(img){max-height:500px;object-fit:contain}.inline-body :global(pre){white-space:pre-wrap;overflow-wrap:anywhere}
  .inline-tools{float:right;justify-content:flex-end;gap:4px;margin:0 0 6px 12px}
  .inline-reading::after{content:"";display:block;clear:both}
</style>

