import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire, registerHooks } from 'node:module';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { compile } from 'svelte/compiler';

const require = createRequire(process.env.TRANSLATION_TEST_DEPS
  ? resolve(process.env.TRANSLATION_TEST_DEPS, 'package.json') : import.meta.url);
const { JSDOM } = require('jsdom');
const apiUrl = new URL('../src/lib/api.js', import.meta.url).href;
const listUrl = new URL('../src/lib/components/EntryList.svelte', import.meta.url).href;
const iconNames = readFileSync(fileURLToPath(listUrl), 'utf8')
  .match(/import\s*\{([^}]+)\}\s*from\s*['"]lucide-svelte['"]/)[1].split(',').map(name=>name.trim());
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier==='lucide-svelte') return {url:'summary:icons',shortCircuit:true};
    if (specifier.endsWith('/InlineArticle.svelte')) return {url:'summary:inline',shortCircuit:true};
    const result=nextResolve(specifier,context);
    return result.url===apiUrl ? {url:'summary:api',shortCircuit:true} : result;
  },
  load(url,context,nextLoad) {
    if(url==='summary:api') return {format:'module',shortCircuit:true,
      source:'export const desktop=true;export const command=(...args)=>globalThis.githubNative(...args);'};
    if(url==='summary:inline') return {format:'module',shortCircuit:true,source:'export default ()=>{};'};
    if(url==='summary:icons') return {format:'module',shortCircuit:true,
      source:`const Icon=()=>{};export {${iconNames.map(name=>`Icon as ${name}`).join(',')}};`};
    if(url.endsWith('.svelte')) return {format:'module',shortCircuit:true,
      source:compile(readFileSync(fileURLToPath(url),'utf8'),{filename:fileURLToPath(url),generate:'client'}).js.code};
    return nextLoad(url,context);
  },
});
const dom=new JSDOM('<!doctype html><html><body></body></html>',{url:'http://app.local/'});
for(const name of ['window','document','navigator','Node','Element','HTMLElement','HTMLMediaElement','Text','Comment','localStorage','MutationObserver','DOMParser']) {
  Object.defineProperty(globalThis,name,{value:dom.window[name],configurable:true});
}
const {createClassComponent}=await import('svelte/legacy');
const {flushSync}=await import('svelte');
const {default:GithubSummary}=await import('../src/lib/components/GithubSummary.svelte');
const {default:EntryList}=await import(listUrl);
const {createSummaryTranslator,cleanGithubSummary,needsChineseSummary,isGithubEntry}=await import('../src/lib/github-summary.js');
const settle=async()=>{for(let i=0;i<8;i++){flushSync();await new Promise(setImmediate);}};
const noStorage=()=>undefined;
function render(component,props) {
  const target=document.createElement('div');document.body.append(target);
  const instance=createClassComponent({component,target,props});
  return {target,async update(next){instance.$set(next);await settle();},close(){instance.$destroy();target.remove();}};
}

test('only English descriptions request translation; Chinese product names and bilingual summaries stay intact',()=>{
  assert.equal(cleanGithubSummary('OpenCodeReview English | 简'),'OpenCodeReview');
  assert.equal(cleanGithubSummary('The only downloader you need. 下载器的集大成者。https://gd.xychr.com/ 简体中文 | English Sponsor Swiftproxy – Premium Global Residential Proxy Network'),'The only downloader you need. 下载器的集大成者。https://gd.xychr.com/');
  assert.equal(needsChineseSummary('Browser automation CLI for AI agents'),true);
  assert.equal(needsChineseSummary("Secure, fast, efficient, battle-tested at Alibaba's scale. Hybrid architecture code review tool: deterministic pipelines + LLM Agent, OpenAI & Anthropic compatible. OpenCodeReview English | 简"),true);
  assert.equal(needsChineseSummary('The only downloader you need. 下载器的集大成者。 简体中文 | English Sponsor Swiftproxy provides 90M+ real residential IPs across 220+ locations worldwide, helping users access global content.'),false);
  assert.equal(needsChineseSummary('在 dsh 里装上插件，无需 API Key，使用 DeepSeek 与 Kimi 模型。 All you do is install.'),false);
  assert.equal(needsChineseSummary('Google DeepMind 发布并开源 CellGemma'),false);
  assert.equal(needsChineseSummary('人工智能工具'),false);
  assert.equal(needsChineseSummary(''),false);
  assert.equal(isGithubEntry({sourceTitle:'GitHub Trending · 周榜'}),true);
  assert.equal(isGithubEntry({url:'https://github.com/owner/repo'},{folder:'其他'}),true);
  assert.equal(isGithubEntry({url:'https://github.com.evil.test/owner/repo'},{folder:'新闻资讯'}),false);
  assert.equal(isGithubEntry({}, {kind:'github'}),true);
});

test('concurrent ranks share one request and a new translator reuses the persisted result',async()=>{
  const data=new Map();
  const storage=()=>({getItem:key=>data.get(key),setItem:(key,value)=>data.set(key,value)});
  let calls=0,complete;
  const translate=createSummaryTranslator(async(name,args)=>{
    calls++;assert.equal(name,'translate_html');assert.equal(args.texts.length,1);
    return new Promise(resolve=>{complete=resolve;});
  },storage);
  const first=translate('Shared repository description for all ranks');
  const second=translate('Shared repository description for all ranks');
  await settle();assert.equal(calls,1);
  complete(['<b>各榜单共享的项目简介</b>']);
  assert.deepEqual(await Promise.all([first,second]),['各榜单共享的项目简介','各榜单共享的项目简介']);
  assert.equal(await translate('Shared repository description for all ranks'),'各榜单共享的项目简介');
  const fresh=createSummaryTranslator(()=>{throw new Error('cache missed');},storage);
  assert.equal(await fresh('Shared repository description for all ranks'),'各榜单共享的项目简介');
  assert.equal(calls,1);
});

test('input is escaped and HTML output becomes plain text, including when cache storage is unavailable',async()=>{
  const translate=createSummaryTranslator(async(name,args)=>{
    assert.ok(args.texts[0].includes('&lt;img'));
    assert.ok(!args.texts[0].includes('<img'));
    return ['<p>安全中文 &amp; 说明</p><script>danger()</script><img src=x onerror="danger()">'];
  },()=>{throw new Error('storage blocked');});
  assert.equal(await translate('Describe <img src=x onerror="danger()"> and more'),'安全中文 & 说明');
});

test('empty responses, same-text echoes and errors are retryable and never cached',async()=>{
  for(const response of [[],[''],['English source text to translate'],new Error('offline')]) {
    let attempts=0;
    const translate=createSummaryTranslator(async()=>{
      attempts++;
      if(attempts>1)return ['中文简介'];
      if(response instanceof Error)throw response;
      return response;
    },noStorage);
    await assert.rejects(translate('English source text to translate'));
    assert.equal(await translate('English source text to translate'),'中文简介');
    assert.equal(attempts,2);
  }
});

test('translation queue limits simultaneous native requests to two',async()=>{
  let active=0,peak=0;
  const completions=[];
  const translate=createSummaryTranslator(()=>new Promise(resolve=>{
    active++;peak=Math.max(peak,active);
    completions.push(()=>{active--;resolve(['并发中文译文']);});
  }),noStorage);
  const results=Array.from({length:5},(_,i)=>translate(`Queue repository description number ${i}`));
  await settle();assert.equal(completions.length,2);
  while(completions.length){completions.shift()();await settle();}
  assert.equal((await Promise.all(results)).length,5);assert.equal(peak,2);
});

test('real GitHub list retains one-line original followed by Chinese, leaving non-GitHub and bilingual entries alone',async()=>{
  const calls=[];
  globalThis.githubNative=async(name,args)=>{calls.push(args.texts[0]);return ['为 AI 智能体提供浏览器自动化能力。'];};
  const descriptions=[
    'Browser automation toolkit for agents in this list integration test.',
    '普通中文简介，支持 Claude 和 Gemini。 Existing bilingual content.',
    'English news content outside the GitHub category stays untouched.',
  ];
  const view=render(EntryList,{desktop:true,hasSubscriptions:true,
    library:{subscriptions:[{id:1,folder:'GitHub',title:'GitHub Trending · 周榜',url:'https://example.com/github'},
      {id:2,folder:'新闻资讯',title:'新闻',url:'https://example.com/news'}]},
    entries:descriptions.map((summary,index)=>({id:index+1,subscriptionId:index===2?2:1,
      title:`项目 ${index}`,summary,sourceTitle:index===2?'新闻':'GitHub Trending · 周榜',publishedAt:1})),
  });
  try {
    await settle();
    assert.deepEqual(calls,[descriptions[0]]);
    const original=view.target.querySelector('.github-summary .original');
    assert.equal(original.textContent,descriptions[0]);
    assert.equal(original.title,descriptions[0]);
    assert.ok(original.nextElementSibling.classList.contains('translated'));
    assert.equal(original.nextElementSibling.textContent,'为 AI 智能体提供浏览器自动化能力。');
    assert.equal(view.target.querySelector('.existing-summary').textContent,descriptions[1]);
    assert.equal(view.target.querySelector('p.summary').textContent,descriptions[2]);
    assert.equal(view.target.querySelectorAll('.article-link').length,3);
  }finally{view.close();}
});

test('offscreen rows wait for visibility and observer disconnects on unmount',async()=>{
  const observers=[];let calls=0;
  globalThis.IntersectionObserver=class {
    constructor(callback){this.callback=callback;observers.push(this);}
    observe(){}
    disconnect(){this.disconnected=true;}
  };
  globalThis.githubNative=async()=>{calls++;return ['可见行的中文简介'];};
  const view=render(GithubSummary,{desktop:true,text:'Lazy visible repository description for observer test'});
  try{
    await settle();assert.equal(calls,0);
    observers[0].callback([{isIntersecting:false}]);await settle();assert.equal(calls,0);
    observers[0].callback([{isIntersecting:true}]);await settle();assert.equal(calls,1);
    assert.equal(view.target.querySelector('.translated').textContent,'可见行的中文简介');
  }finally{view.close();delete globalThis.IntersectionObserver;}
  assert.equal(observers[0].disconnected,true);
});

test('GitHub disclosure keeps the bilingual summary mounted, toggles each row independently and leaves title reading intact',async()=>{
  let calls=0;
  const opened=[];
  globalThis.githubNative=async()=>{calls++;return ['让智能体使用 Markdown、Bases 和 JSON Canvas 处理 Obsidian 笔记。'.repeat(8)];};
  const entries=[
    {id:301,title:'obsidianmd/obsidian-skills',summary:'Teach your agent to use Obsidian and open formats including Markdown, Bases and JSON Canvas. Disclosure regression fixture.',sourceTitle:'GitHub Trending · 周榜'},
    {id:302,title:'中文项目',summary:'这是已有的中文简介，保留现有翻译并支持独立展开。'.repeat(8),sourceTitle:'GitHub Trending · 日榜'},
    {id:303,title:'普通新闻',summary:'普通新闻仍然展开正文。',sourceTitle:'新闻'},
    {id:304,title:'无简介项目',summary:'',sourceTitle:'GitHub Trending · 月榜'},
  ];
  const view=render(EntryList,{desktop:true,hasSubscriptions:true,
    entries:entries.map((entry,index)=>({...entry,publishedAt:1000-index})),onread:entry=>opened.push(entry.id)});
  try{
    await settle();
    const rows=[...view.target.querySelectorAll('.news-item')];
    const toggle=rows[0].querySelector('.article-expand');
    const summary=rows[0].querySelector('.github-summary');
    const original=summary.querySelector('.original');
    const translated=summary.querySelector('.translated');
    assert.equal(toggle.getAttribute('aria-label'),'展开简介');
    assert.equal(toggle.getAttribute('aria-expanded'),'false');
    assert.ok(rows[0].querySelector(`[id="${toggle.getAttribute('aria-controls')}"]`).contains(summary));
    toggle.click();await settle();
    assert.equal(toggle.getAttribute('aria-label'),'收起简介');
    assert.equal(toggle.getAttribute('aria-expanded'),'true');
    assert.ok(summary.classList.contains('expanded'));
    assert.equal(rows[0].querySelector('.original'),original);
    assert.equal(rows[0].querySelector('.translated'),translated);
    assert.equal(original.nextElementSibling,translated);
    assert.equal(original.title,entries[0].summary);
    assert.equal(rows[1].querySelector('.github-summary').classList.contains('expanded'),false);
    rows[1].querySelector('.article-expand').click();await settle();
    assert.ok(rows[1].querySelector('.github-summary').classList.contains('expanded'));
    toggle.click();await settle();
    assert.equal(summary.classList.contains('expanded'),false);
    assert.equal(toggle.getAttribute('aria-expanded'),'false');
    assert.equal(rows[0].querySelector('.translated'),translated);
    assert.equal(calls,1);
    assert.deepEqual(opened,[]);
    rows[0].querySelector('.article-link').click();await settle();
    assert.deepEqual(opened,[301]);
    for(const row of rows.slice(2)){
      const articleToggle=row.querySelector('.article-expand');
      assert.equal(articleToggle.getAttribute('aria-label'),'展开正文');
      articleToggle.click();await settle();
      assert.equal(articleToggle.getAttribute('aria-label'),'收起正文');
      assert.equal(row.querySelector('.github-summary'),null);
    }
  }finally{view.close();}
});

test('expanding during translation retains the pending request and displays its result in place',async()=>{
  let calls=0,complete;
  globalThis.githubNative=()=>{calls++;return new Promise(resolve=>{complete=resolve;});};
  const view=render(EntryList,{desktop:true,hasSubscriptions:true,entries:[{
    id:401,title:'owner/pending',sourceTitle:'GitHub Trending · 周榜',
    summary:'A pending translation must survive expanding and collapsing its repository description.',
  }]});
  try{
    await settle();
    const summary=view.target.querySelector('.github-summary');
    const toggle=view.target.querySelector('.article-expand');
    assert.ok(summary.querySelector('[role="status"]'));
    toggle.click();await settle();
    assert.equal(view.target.querySelector('.github-summary'),summary);
    complete(['翻译完成后直接显示在已展开的简介里。']);await settle();
    assert.equal(calls,1);
    assert.equal(summary.querySelector('.translated').textContent,'翻译完成后直接显示在已展开的简介里。');
    assert.ok(summary.classList.contains('expanded'));
    assert.equal(summary.querySelector('[role="status"]'),null);
  }finally{view.close();}
});

test('changed descriptions ignore late translations and destroyed rows never get reinserted',async()=>{
  const pending=[];
  globalThis.githubNative=(name,args)=>new Promise(resolve=>pending.push({text:args.texts[0],resolve}));
  const view=render(GithubSummary,{desktop:true,text:'Original description awaiting a late network response'});
  await settle();
  await view.update({text:'Replacement description has a different purpose'});
  assert.equal(pending.length,2);
  pending[1].resolve(['新项目用途']);await settle();
  assert.equal(view.target.querySelector('.translated').textContent,'新项目用途');
  pending[0].resolve(['旧项目用途']);await settle();
  assert.equal(view.target.querySelector('.translated').textContent,'新项目用途');
  await view.update({text:'Removed description with a final pending request'});
  view.close();pending[2].resolve(['不应再插入的内容']);await settle();
  assert.equal(view.target.children.length,0);
});

test('failed rows keep English and retry in place without opening the article',async()=>{
  let attempts=0;
  globalThis.githubNative=async()=>{attempts++;if(attempts===1)throw new Error('offline');return ['重试后中文简介'];};
  const view=render(GithubSummary,{desktop:true,text:'Retryable summary for a repository with network failure'});
  try{
    await settle();assert.ok(view.target.querySelector('.original'));
    const retry=view.target.querySelector('.retry-translation');assert.ok(retry);
    retry.click();await settle();
    assert.equal(view.target.querySelector('.translated').textContent,'重试后中文简介');assert.equal(attempts,2);
  }finally{view.close();}
});

test('browser preview and Chinese descriptions never call the native translation API',async()=>{
  let calls=0;globalThis.githubNative=async()=>{calls++;return ['不该请求'];};
  const view=render(GithubSummary,{desktop:false,text:'English description in a browser preview'});
  try{
    await settle();assert.equal(calls,0);
    await view.update({desktop:true,text:'中文简介支持 OpenAI SDK 与 GitHub Actions'});
    assert.equal(calls,0);assert.ok(view.target.querySelector('.existing-summary'));
  }finally{view.close();}
});
