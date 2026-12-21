// Real App + EntryList; only unrelated child surfaces and native I/O are mocked.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire, registerHooks } from 'node:module';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { compile } from 'svelte/compiler';
import { saveOverview } from '../src/lib/overview.js';

const require = createRequire(process.env.TRANSLATION_TEST_DEPS
  ? resolve(process.env.TRANSLATION_TEST_DEPS, 'package.json') : import.meta.url);
const { JSDOM } = require('jsdom');
const appUrl = new URL('../src/App.svelte', import.meta.url).href;
const listUrl = new URL('../src/lib/components/EntryList.svelte', import.meta.url).href;
const apiUrl = new URL('../src/lib/api.js', import.meta.url).href;
const icons = [...new Set([appUrl, listUrl].flatMap(url =>
  readFileSync(fileURLToPath(url), 'utf8').match(/import\s*\{([^}]+)\}\s*from\s*['"]lucide-svelte['"]/)[1]
    .split(',').map(name => name.trim())))];
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === 'lucide-svelte') return { url: 'category:icons', shortCircuit: true };
    if ([appUrl,listUrl].includes(context.parentURL) && specifier.endsWith('.svelte') && !specifier.endsWith('/EntryList.svelte')) {
      return { url: `category:child:${specifier.split('/').at(-1)}`, shortCircuit: true };
    }
    const result = nextResolve(specifier, context);
    return result.url === apiUrl ? { url: 'category:api', shortCircuit: true } : result;
  },
  load(url, context, nextLoad) {
    if (url === 'category:icons') return { format: 'module', shortCircuit: true,
      source: `const Icon=()=>{}; export {${icons.map(name => `Icon as ${name}`).join(',')}};` };
    if (url === 'category:api') return { format: 'module', shortCircuit: true,
      source: `export const desktop=true;
        export const command=(...args)=>globalThis.categoryFixture.command(...args);
        export const errorMessage=error=>error.message;
        export async function subscribeToLibrary(callback) {
          const fixture=globalThis.categoryFixture; fixture.libraryUpdated=callback;
          return ()=>{fixture.libraryUpdated=null;};
        }` };
    if (url.startsWith('category:child:')) return { format: 'module', shortCircuit: true,
      source: `export default function Child(anchor,props) {
        globalThis.categoryFixture.surfaces[${JSON.stringify(url.split(':').at(-1))}]=props;
      }` };
    if (url === appUrl || url === listUrl) return { format: 'module', shortCircuit: true,
      source: compile(readFileSync(fileURLToPath(url), 'utf8'), {
        filename: fileURLToPath(url), generate: 'client',
      }).js.code };
    return nextLoad(url, context);
  },
});
const dom = new JSDOM('<!doctype html><html><body></body></html>', { url: 'http://app.local/' });
for (const name of ['window','document','navigator','Node','Element','HTMLElement','HTMLMediaElement','Text','Comment','localStorage','MutationObserver']) {
  Object.defineProperty(globalThis, name, { value: dom.window[name], configurable: true });
}
const { createClassComponent } = await import('svelte/legacy');
const { flushSync } = await import('svelte');
// Import by URL so App is not mistaken for an unrelated child component.
const { default: App } = await import(appUrl);
async function settle() {
  for (let count=0; count<8; count++) { flushSync(); await new Promise(setImmediate); }
}
const folders = ['AI 与研究','LINUX DO','新闻资讯','博客与阅读','GitHub','自定义分类','AI 与研究',''];
async function fixture() {
  localStorage.clear();
  saveOverview({ version:1, mode:'sidebar', initialized:true, cards:[] }, localStorage);
  const backend = {
    surfaces:{}, calls:[], libraryUpdated:null,
    library:{ subscriptions:folders.map((folder,index)=>({
      id:index+1, folder, title:`来源 ${index+1}`, url:'https://example.com/feed', kind:'rss',
    })), counts:{} },
    async command(name,args) {
      this.calls.push({name,args});
      if (name==='get_library') return structuredClone(this.library);
      if (name==='list_entries') return {
        items:this.library.subscriptions.filter(source=>!args.query.subscriptionId || source.id===args.query.subscriptionId)
          .map(source=>({id:source.id, subscriptionId:source.id, title:`文章 ${source.id}`, sourceTitle:source.title, publishedAt:1})),
        cursor:null, hasMore:false,
      };
      throw new Error(`Unexpected command: ${name}`);
    },
  };
  globalThis.categoryFixture=backend;
  const target=document.createElement('div'); document.body.append(target);
  const app=createClassComponent({component:App,target,props:{}});
  await settle();
  return {
    backend,target,
    category:()=>target.querySelector('select[aria-label="全部分类"]'),
    source:()=>target.querySelector('select[aria-label="信息来源"]'),
    selected:()=>target.querySelector('.topic-tabs button[aria-pressed="true"]')?.textContent.trim(),
    titles:()=>[...target.querySelectorAll('.article-link h3')].map(node=>node.textContent),
    async tab(label) {
      const button=[...target.querySelectorAll('.topic-tabs button')].find(node=>node.textContent.trim()===label);
      assert.ok(button, `category tab ${label} exists`); button.click(); await settle();
    },
    async change(select,value) { select.value=value; select.dispatchEvent(new dom.window.Event('change',{bubbles:true})); await settle(); },
    async sidebar(source=null) { backend.surfaces['Sidebar.svelte'].onselect('all',source); await settle(); },
    async refresh() { await backend.libraryUpdated(); await settle(); },
    close() { app.$destroy(); target.remove(); },
  };
}

test('all actual categories including custom and unfiled are available in both controls', async()=>{
  const view=await fixture();
  try {
    const expected=['AI 与研究','LINUX DO','新闻资讯','博客与阅读','GitHub','自定义分类','我的订阅'];
    assert.deepEqual([...view.target.querySelectorAll('.topic-tabs button')].map(node=>node.textContent.trim()),['全部',...expected]);
    assert.deepEqual([...view.category().options].slice(1).map(option=>option.value),expected);
    await view.tab('我的订阅');
    assert.equal(view.category().value,'我的订阅'); assert.deepEqual(view.titles(),['文章 8']);
  } finally { view.close(); }
});

test('tabs and category selector share selection, source choices and visible articles', async()=>{
  const view=await fixture();
  try {
    await view.tab('博客与阅读');
    assert.equal(view.category().value,'博客与阅读'); assert.equal(view.selected(),'博客与阅读');
    assert.deepEqual(view.titles(),['文章 4']);
    assert.deepEqual([...view.source().options].map(option=>option.value),['','4']);
    await view.change(view.category(),'GitHub');
    assert.equal(view.selected(),'GitHub'); assert.deepEqual(view.titles(),['文章 5']);
    await view.change(view.category(),'');
    assert.equal(view.selected(),'全部'); assert.equal(view.titles().length,8);
  } finally { view.close(); }
});

test('sidebar source selection aligns its category and global view clears the old category', async()=>{
  const view=await fixture();
  try {
    await view.tab('AI 与研究'); await view.sidebar(4);
    assert.equal(view.category().value,'博客与阅读'); assert.equal(view.selected(),'博客与阅读');
    assert.equal(view.source().value,'4'); assert.deepEqual(view.titles(),['文章 4']);
    await view.sidebar(); assert.equal(view.selected(),'全部'); assert.equal(view.titles().length,8);
  } finally { view.close(); }
});

test('clearing a source keeps category, while switching category clears source restriction', async()=>{
  const view=await fixture();
  try {
    await view.change(view.category(),'AI 与研究'); await view.change(view.source(),'1');
    assert.deepEqual(view.titles(),['文章 1']);
    await view.change(view.source(),'');
    assert.equal(view.category().value,'AI 与研究'); assert.deepEqual(view.titles(),['文章 7','文章 1']);
    await view.change(view.source(),'1'); await view.tab('新闻资讯');
    assert.equal(view.source().value,''); assert.equal(view.selected(),'新闻资讯');
    assert.equal(view.backend.calls.filter(call=>call.name==='list_entries').at(-1).args.query.subscriptionId,null);
    assert.deepEqual(view.titles(),['文章 3']);
  } finally { view.close(); }
});

test('library updates add new categories and clear a removed selected category', async()=>{
  const view=await fixture();
  try {
    view.backend.library.subscriptions.push({id:9,folder:'新分类',title:'来源 9',url:'https://example.com/new'});
    await view.refresh(); await view.tab('新分类'); assert.deepEqual(view.titles(),['文章 9']);
    view.backend.library.subscriptions=view.backend.library.subscriptions.filter(source=>source.id!==9);
    await view.refresh(); assert.equal(view.selected(),'全部'); assert.equal(view.category().value,'');
    assert.equal(view.titles().length,8);
  } finally { view.close(); }
});

test('moving or deleting the selected source cannot leave an invisible conflicting filter', async()=>{
  const view=await fixture();
  try {
    await view.sidebar(1);
    view.backend.library.subscriptions.find(source=>source.id===1).folder='移动后分类';
    await view.refresh(); assert.equal(view.selected(),'移动后分类'); assert.deepEqual(view.titles(),['文章 1']);
    view.backend.library.subscriptions=view.backend.library.subscriptions.filter(source=>source.id!==1);
    await view.refresh(); assert.equal(view.source().value,''); assert.equal(view.selected(),'全部');
    assert.equal(view.titles().length,7);
  } finally { view.close(); }
});
