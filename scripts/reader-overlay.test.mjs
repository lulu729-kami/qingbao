// Run with: node --conditions=browser --test scripts/reader-overlay.test.mjs
// TRANSLATION_TEST_DEPS may point at an external jsdom installation prefix.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { compile } from "svelte/compiler";

const require = createRequire(
  process.env.TRANSLATION_TEST_DEPS
    ? resolve(process.env.TRANSLATION_TEST_DEPS, "package.json")
    : import.meta.url,
);
const { JSDOM } = require("jsdom");
const apiUrl = new URL("../src/lib/api.js", import.meta.url).href;

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "lucide-svelte") {
      return { url: "mock:icons", shortCircuit: true };
    }
    if (specifier === "@tauri-apps/api/event") {
      return { url: "mock:events", shortCircuit: true };
    }
    const result = nextResolve(specifier, context);
    return result.url === apiUrl
      ? { url: "mock:api", shortCircuit: true }
      : result;
  },
  load(url, context, nextLoad) {
    if (url === "mock:icons") {
      return {
        format: "module",
        shortCircuit: true,
        source: `const Icon = () => {};
          export { Icon as ArrowLeft, Icon as BookOpen, Icon as Check, Icon as Clock3,
            Icon as ExternalLink, Icon as Headphones, Icon as Languages, Icon as LoaderCircle,
            Icon as Play, Icon as Plus, Icon as RefreshCw, Icon as Rss, Icon as Star,
            Icon as Upload, Icon as Video, Icon as X };`,
      };
    }
    if (url === "mock:api") {
      return {
        format: "module",
        shortCircuit: true,
        source: `export const command = (...args) => globalThis.readerNative.command(...args);
          export const errorMessage = error => error.message;`,
      };
    }
    if (url === "mock:events") {
      return {
        format: "module",
        shortCircuit: true,
        source: `export async function listen() {
          const native = globalThis.readerNative;
          native.listeners++;
          return () => native.listeners--;
        }`,
      };
    }
    if (url.endsWith(".svelte")) {
      const filename = fileURLToPath(url);
      return {
        format: "module",
        shortCircuit: true,
        source: compile(readFileSync(filename, "utf8"), {
          filename,
          generate: "client",
        }).js.code,
      };
    }
    return nextLoad(url, context);
  },
});

const dom = new JSDOM("<!doctype html><html><body></body></html>");
for (const name of ["window", "document", "navigator", "Node", "Element", "HTMLElement", "Text", "Comment", "DOMParser"]) {
  Object.defineProperty(globalThis, name, { value: dom.window[name], configurable: true });
}
globalThis.requestAnimationFrame = callback => setTimeout(callback, 0);
globalThis.cancelAnimationFrame = clearTimeout;
globalThis.ResizeObserver = class { observe() {} disconnect() {} };
dom.window.HTMLElement.prototype.getBoundingClientRect = () => ({
  left: 550, top: 60, width: 890, height: 860,
});

const { createClassComponent } = await import("svelte/legacy");
const { flushSync } = await import("svelte");
const { default: Reader } = await import("../src/lib/components/Reader.svelte");
const { default: InlineArticle } = await import("../src/lib/components/InlineArticle.svelte");
const settle = async () => {
  for (let count = 0; count < 6; count++) {
    flushSync();
    await new Promise(setImmediate);
  }
};

async function fixture({ delayShow = false, delayTranslation = false, props = {} } = {}) {
  const native = {
    visible: false,
    calls: [],
    listeners: 0,
    pendingTranslations: [],
    async command(name, args) {
      this.calls.push({ name, args });
      if (name === "translate_html") {
        const result = args.texts.map(text => `中文译文：${text}`);
        if (delayTranslation) return new Promise(resolve => this.pendingTranslations.push(() => resolve(result)));
        return result;
      }
      if (name === "show_embedded_site") {
        if (delayShow) await new Promise(resolve => { this.finishShow = resolve; });
        // Model creation finishing after an earlier visibility request.
        this.visible = true;
      } else if (name === "set_embedded_site_visible") {
        this.visible = args.visible;
      }
    },
  };
  globalThis.readerNative = native;
  const target = document.createElement("div");
  document.body.append(target);
  const reader = createClassComponent({
    component: Reader,
    target,
    props: {
      desktop: true,
      embedEntry: { id: 1, url: "https://example.com/article", sourceTitle: "示例订阅" },
      ...props,
    },
  });
  await settle();
  return {
    native,
    target,
    async update(props) { reader.$set(props); await settle(); },
    close() { reader.$destroy(); target.remove(); },
  };
}

test("dialogs hide the native page and restore it without navigation or listener recreation", async () => {
  const view = await fixture();
  try {
    assert.equal(view.native.visible, true);
    assert.equal(view.native.listeners, 3);
    await view.update({ overlayOpen: true });
    assert.equal(view.native.visible, false);
    await view.update({ overlayOpen: false });
    assert.equal(view.native.visible, true);
    assert.equal(view.native.calls.filter(call => call.name === "show_embedded_site").length, 1);
    assert.equal(view.native.listeners, 3);
    await view.update({ overlayOpen: true });
    await view.update({ overlayOpen: false });
    await view.update({ overlayOpen: true });
    assert.equal(view.native.visible, false);
    await view.update({ embedEntry: null });
    await view.update({ overlayOpen: false });
    assert.equal(view.native.visible, false);
  } finally { view.close(); }
});

test("a page finishing creation while a dialog is open remains hidden", async () => {
  const view = await fixture({ delayShow: true });
  try {
    assert.equal(typeof view.native.finishShow, "function");
    await view.update({ overlayOpen: true });
    view.native.finishShow();
    await settle();
    assert.equal(view.native.visible, false);
    await view.update({ overlayOpen: false });
    assert.equal(view.native.visible, true);
    assert.equal(view.native.calls.filter(call => call.name === "show_embedded_site").length, 1);
  } finally { view.close(); }
});

const articleEntry = {
  id: 10,
  sourceTitle: "示例 RSS",
  title: "文章缩放验证",
  kind: "article",
  publishedAt: 0,
  contentHtml: "<p>正文、图片和翻译应一起缩放。</p><img src='data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'>",
};

function wheel(node, deltaY, ctrlKey = true) {
  const event = new dom.window.WheelEvent("wheel", {
    deltaY,
    ctrlKey,
    bubbles: true,
    cancelable: true,
  });
  node.dispatchEvent(event);
  flushSync();
  return event;
}

function articleZoom(view) {
  const article = view.target.querySelector("article.article");
  assert.ok(article, "the RSS article is present");
  return Number(article.style.zoom);
}

test("Ctrl+wheel zooms only RSS content, while normal wheel and toolbar inputs retain default behavior", async () => {
  const view = await fixture({ props: { embedEntry: null, entry: articleEntry } });
  try {
    const content = view.target.querySelector(".article-body p");
    assert.equal(articleZoom(view), 1);
    assert.equal(wheel(content, -120, false).defaultPrevented, false);
    assert.equal(articleZoom(view), 1);
    assert.equal(wheel(view.target.querySelector(".toolbar"), -120).defaultPrevented, false);
    assert.equal(articleZoom(view), 1);

    assert.equal(wheel(content, -120).defaultPrevented, true);
    assert.equal(articleZoom(view), 1.1);
    assert.equal(wheel(content, 120).defaultPrevented, true);
    assert.equal(articleZoom(view), 1);
    assert.equal(wheel(content, 0).defaultPrevented, false);
    assert.equal(articleZoom(view), 1);
    const invalid = new dom.window.WheelEvent("wheel", { ctrlKey: true, bubbles: true, cancelable: true });
    Object.defineProperty(invalid, "deltaY", { value: Number.NaN });
    content.dispatchEvent(invalid);
    flushSync();
    assert.equal(invalid.defaultPrevented, false);
    assert.equal(articleZoom(view), 1);
  } finally { view.close(); }
});

test("RSS wheel zoom stays within 50%–300% and ignores hidden reader input", async () => {
  const view = await fixture({ props: { embedEntry: null, entry: articleEntry } });
  try {
    const content = view.target.querySelector(".article-body p");
    for (let step = 0; step < 40; step++) wheel(content, -120);
    assert.equal(articleZoom(view), 3);
    for (let step = 0; step < 50; step++) wheel(content, 120);
    assert.equal(articleZoom(view), 0.5);

    await view.update({ overlayOpen: true });
    assert.equal(wheel(content, -120).defaultPrevented, false);
    assert.equal(articleZoom(view), 0.5);
    await view.update({ overlayOpen: false });
    wheel(content, -120);
    assert.equal(articleZoom(view), 0.6);
  } finally { view.close(); }
});

test("switching articles preserves RSS zoom and its toolbar button restores 100%", async () => {
  const view = await fixture({ props: { embedEntry: null, entry: articleEntry } });
  try {
    wheel(view.target.querySelector(".article-body p"), -120);
    wheel(view.target.querySelector(".article-body p"), -120);
    assert.equal(articleZoom(view), 1.2);
    await view.update({ entry: { ...articleEntry, id: 11, title: "另一篇文章" } });
    assert.equal(articleZoom(view), 1.2);
    const reset = view.target.querySelector('button[aria-label="恢复文章缩放为 100%"]');
    assert.ok(reset);
    assert.match(reset.textContent, /120%/);
    reset.click();
    await settle();
    assert.equal(articleZoom(view), 1);
    assert.match(reset.textContent, /100%/);
  } finally { view.close(); }
});

test("article links keep fragments inside the content pane while source links remain external", async () => {
  const external = [];
  const view = await fixture({ props: {
    embedEntry: null,
    entry: { ...articleEntry, url: "https://example.org/story", contentHtml: '<a href="https://example.org/story#section">目录</a><h2 id="mudu-content-section">正文</h2><a href="https://example.net/source#detail">出处</a>' },
    onexternal: url => external.push(url),
  } });
  try {
    const pane = view.target.querySelector(".reader > .scroll");
    const scrolls = [];
    pane.scrollTo = options => scrolls.push(options);
    pane.scrollTop = 30;
    pane.getBoundingClientRect = () => ({ top: 80 });
    const body = view.target.querySelector(".article-body");
    body.querySelector("h2").getBoundingClientRect = () => ({ top: 480 });
    body.querySelector("a").click();
    await settle();
    assert.deepEqual(scrolls, [{ top: 418, behavior: "smooth" }]);
    assert.deepEqual(external, []);
    body.querySelector('a[href="https://example.net/source#detail"]').click();
    await settle();
    assert.deepEqual(external, ["https://example.net/source#detail"]);
  } finally { view.close(); }
});

test("Juya cached articles gain working overview links when mounted and after switching issues", async () => {
  const content = number => `<h2>概览</h2><ul><li>要闻${number} <a href="https://example.org/source">↗</a> <code>#${number}</code></li></ul><h2>详情</h2><h3>要闻${number} <code>#${number}</code></h3><p>正文</p>`;
  const external = [];
  const view = await fixture({ props: {
    embedEntry: null,
    entry: { ...articleEntry, url: "https://daily.juya.uk/issues/2026-11-21/", contentHtml: content(24) },
    onexternal: url => external.push(url),
  } });
  try {
    let body = view.target.querySelector(".article-body");
    assert.equal(body.querySelector("h3").id, "mudu-content-juya-news-24");
    const pane = view.target.querySelector(".reader > .scroll");
    const scrolls = [];
    pane.scrollTo = options => scrolls.push(options);
    body.querySelector("h3").getBoundingClientRect = () => ({ top: 460 });
    body.querySelector("li [data-mudu-jump-title]").click();
    await settle();
    assert.equal(scrolls.length, 1);
    assert.deepEqual(external, []);
    await view.update({ entry: { ...articleEntry, id: 12, url: "https://daily.juya.uk/issues/2026-11-20/", contentHtml: content(3) } });
    body = view.target.querySelector(".article-body");
    assert.equal(body.querySelector("h3").id, "mudu-content-juya-news-3");
    assert.equal(body.querySelector("#mudu-content-juya-news-24"), null);
    assert.equal(body.querySelectorAll("[data-mudu-jump-title]").length, 1);
  } finally { view.close(); }
});


test("English RSS automatically inserts a Chinese translation after each original paragraph", async () => {
  const view = await fixture({props:{embedEntry:null, entry:{...articleEntry,id:501,title:'A practical guide to local models',contentHtml:'<p>First original English paragraph for the reader.</p><p>Second original English paragraph remains visible.</p>'}}});
  try {
    const paragraphs=[...view.target.querySelectorAll('.article-body > p')];
    assert.equal(paragraphs.length,4);
    assert.equal(paragraphs[0].textContent,'First original English paragraph for the reader.');
    assert.equal(paragraphs[1].className,'tf-translation');
    assert.equal(paragraphs[2].textContent,'Second original English paragraph remains visible.');
    assert.equal(paragraphs[3].className,'tf-translation');
    const toggle=view.target.querySelector('[aria-label="文章双语翻译"]');
    toggle.click(); await settle();
    assert.equal(view.target.querySelectorAll('.tf-translation').length,0);
    await view.update({overlayOpen:true}); await view.update({overlayOpen:false});
    assert.equal(view.target.querySelectorAll('.tf-translation').length,0,'manual off survives overlay changes');
  } finally {view.close();}
});

test("stale automatic English translations cannot appear in the next Chinese RSS article", async () => {
  const view=await fixture({delayTranslation:true,props:{embedEntry:null,entry:{...articleEntry,id:502,title:'First article in English',contentHtml:'<p>This English paragraph is waiting for translation.</p>'}}});
  try {
    assert.ok(view.native.pendingTranslations.length>0);
    await view.update({entry:{...articleEntry,id:503,contentHtml:'<p>这是一篇新的中文文章，不需要翻译。</p>'}});
    for(const finish of view.native.pendingTranslations) finish();
    await settle();
    assert.equal(view.target.querySelectorAll('.tf-translation').length,0);
    assert.equal(view.target.querySelector('.article-body').textContent,'这是一篇新的中文文章，不需要翻译。');
  } finally {view.close();}
});


test("inline English RSS expands into alternating original and translated paragraphs",async()=>{
 const calls=[];
 globalThis.readerNative={command:async(name,args)=>{
   calls.push(name);
   if(name==='get_entry')return {id:601,url:'https://example.com/post',contentHtml:'<p>First English paragraph about a new product.</p><p>Second English paragraph with more useful details.</p>'};
   if(name==='translate_html')return args.texts.map(text=>`中文译文：${text}`);
 }};
 const target=document.createElement('div');document.body.append(target);
 const component=createClassComponent({component:InlineArticle,target,props:{entry:{id:601}}});
 try{
  await settle();
  const paragraphs=[...target.querySelectorAll('.inline-body > p')];
  assert.equal(paragraphs.length,4);
  assert.equal(paragraphs[0].textContent,'First English paragraph about a new product.');
  assert.equal(paragraphs[1].className,'tf-translation');
  assert.equal(paragraphs[3].className,'tf-translation');
  assert.equal(calls.filter(name=>name==='get_entry').length,1);
  target.querySelector('.inline-tools button').click();await settle();
  assert.equal(target.querySelectorAll('.tf-translation').length,0);
 }finally{component.$destroy();target.remove();}
});

test("collapsing an inline article discards pending automatic translations",async()=>{
 const pending=[];
 globalThis.readerNative={command:async(name,args)=>{
  if(name==='get_entry')return {id:602,url:'https://example.com/next',contentHtml:'<p>An English paragraph is waiting for translation.</p>'};
  if(name==='translate_html')return new Promise(resolve=>pending.push(()=>resolve(args.texts.map(()=> '已翻译'))));
 }};
 const target=document.createElement('div');document.body.append(target);
 const component=createClassComponent({component:InlineArticle,target,props:{entry:{id:602}}});
 await settle();assert.ok(pending.length);
 component.$destroy();for(const finish of pending)finish();await settle();
 assert.equal(target.querySelectorAll('.tf-translation').length,0);target.remove();
});
