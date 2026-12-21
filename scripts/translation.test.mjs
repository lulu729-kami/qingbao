// Run with: node --experimental-vm-modules --test scripts/translation.test.mjs
// jsdom may be installed outside this project; point TRANSLATION_TEST_DEPS at
// that installation's prefix (the directory containing node_modules).
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import test from "node:test";
import vm from "node:vm";

const require = createRequire(
  process.env.TRANSLATION_TEST_DEPS
    ? resolve(process.env.TRANSLATION_TEST_DEPS, "package.json")
    : import.meta.url,
);
const { JSDOM } = require("jsdom");
const source = await readFile(new URL("../src/lib/translate.js", import.meta.url), "utf8");

async function translationFixture(html, request) {
  const dom = new JSDOM(`<!doctype html><html><body>${html}</body></html>`);
  const calls = [];
  const context = vm.createContext({
    window: dom.window,
    document: dom.window.document,
    DOMParser: dom.window.DOMParser,
    HTMLElement: dom.window.HTMLElement,
    Node: dom.window.Node,
    AbortController,
    console,
    setTimeout,
    clearTimeout,
  });
  const backend = new vm.SyntheticModule(["command", "errorMessage"], function () {
    this.setExport("command", async (name, args) => {
      assert.equal(name, "translate_html");
      calls.push(args.texts);
      return request
        ? request(args.texts)
        : args.texts.map((text) => `译文：${text}`);
    });
    this.setExport("errorMessage", (error) =>
      typeof error === "string" ? error : error.message,
    );
  }, { context });
  const module = new vm.SourceTextModule(source, { context });
  await module.link((specifier) => {
    assert.equal(specifier, "./api.js");
    return backend;
  });
  await module.evaluate();
  return { api: module.namespace, document: dom.window.document, calls, dom };
}

test("translates the title when the supplied root is the h1 itself", async () => {
  const { api, document, calls } = await translationFixture("<h1>Hello world</h1>");
  const heading = document.querySelector("h1");
  const result = await api.translateElement(heading);
  assert.equal(result.total, 1);
  assert.equal(calls.flat().length, 1);
  assert.equal(heading.nextElementSibling?.className, "tf-translation");
  assert.match(heading.nextElementSibling.textContent, /Hello world/);
  assert.equal(heading.textContent, "Hello world");
});

test("skips Chinese and code while translating each leaf paragraph once", async () => {
  const { api, document, calls } = await translationFixture(`
    <article>
      <h2>Getting started</h2>
      <p>这是一段中文，已经可以直接阅读。</p>
      <ul><li><p>Install this package</p></li></ul>
      <pre><p>Do not translate this code</p></pre>
      <p>这又是一段中文，不需要翻译。</p>
    </article>
  `);
  const result = await api.translateElement(document.querySelector("article"));
  assert.equal(result.total, 2);
  assert.equal(calls.flat().length, 2);
  assert.equal(document.querySelectorAll(".tf-translation").length, 2);
  assert.equal(document.querySelector("pre .tf-translation"), null);
});

test("restoring a title removes its sibling translation without changing the title", async () => {
  const { api, document } = await translationFixture("<h1>Hello world</h1><p>Next paragraph</p>");
  const heading = document.querySelector("h1");
  await api.translateElement(heading);
  assert.equal(document.querySelectorAll(".tf-translation").length, 1);
  api.restoreTranslations(heading);
  assert.equal(document.querySelectorAll(".tf-translation").length, 0);
  assert.equal(heading.textContent, "Hello world");
  assert.equal(heading.nextElementSibling.textContent, "Next paragraph");
});

test("restoring an article removes only inserted translations", async () => {
  const { api, document } = await translationFixture("<article><p>Hello <b>world</b></p></article>");
  const root = document.querySelector("article");
  const original = root.innerHTML;
  await api.translateElement(root);
  api.restoreTranslations(root);
  assert.equal(root.innerHTML, original);
});

test("returns the real error and zero successes when every paragraph fails", async () => {
  const failure = new Error("无法连接翻译服务，请检查网络");
  const { api, document } = await translationFixture(
    `<article>${Array.from({ length: 5 }, (_, index) => `<p>English paragraph ${index}</p>`).join("")}</article>`,
    async () => { throw failure; },
  );
  const result = await api.translateElement(document.querySelector("article"));
  assert.equal(result.total, 5);
  assert.equal(result.translated, 0);
  assert.equal(result.failed, 5);
  assert.equal(result.error.message, failure.message);
  assert.equal(document.querySelectorAll(".tf-translation").length, 0);
});

test("reports partial success by paragraph and preserves successful translations", async () => {
  const failure = new Error("翻译服务返回 HTTP 503");
  const { api, document } = await translationFixture(
    `<article>${Array.from({ length: 5 }, (_, index) => `<p>English paragraph ${index}</p>`).join("")}</article>`,
    async (texts) => {
      if (texts.some((text) => text.includes("paragraph 4"))) throw failure;
      return texts.map(() => "已翻译");
    },
  );
  const result = await api.translateElement(document.querySelector("article"));
  assert.equal(result.total, 5);
  assert.equal(result.translated, 4);
  assert.equal(result.failed, 1);
  assert.equal(result.error.message, failure.message);
  assert.equal(document.querySelectorAll(".tf-translation").length, 4);
});

test("an aborted request cannot insert its late response", async () => {
  let finishRequest;
  const { api, document } = await translationFixture(
    "<article><p>Hello world</p></article>",
    () => new Promise((resolve) => { finishRequest = resolve; }),
  );
  const controller = new AbortController();
  const pending = api.translateElement(document.querySelector("article"), {
    signal: controller.signal,
  });
  assert.equal(typeof finishRequest, "function");
  controller.abort();
  finishRequest(["过期译文"]);
  const result = await pending;
  assert.equal(result.translated, 0);
  assert.equal(document.querySelectorAll(".tf-translation").length, 0);
});

test("switching a persistent title cannot display the previous entry's response", async () => {
  let finishRequest;
  const { api, document } = await translationFixture(
    "<h1>Previous article</h1>",
    () => new Promise((resolve) => { finishRequest = resolve; }),
  );
  const heading = document.querySelector("h1");
  const controller = new AbortController();
  const pending = api.translateElement(heading, { signal: controller.signal });
  controller.abort();
  api.restoreTranslations(heading);
  heading.textContent = "Next article";
  finishRequest(["上一篇文章"]);
  await pending;
  assert.equal(document.querySelectorAll(".tf-translation").length, 0);
  assert.equal(heading.textContent, "Next article");
});

test("cancelling an old run does not overwrite a newer successful run", async () => {
  let finishOldRequest;
  let requests = 0;
  const { api, document } = await translationFixture(
    "<article><p>Hello world</p></article>",
    () => {
      requests += 1;
      return requests === 1
        ? new Promise((resolve) => { finishOldRequest = resolve; })
        : ["当前译文"];
    },
  );
  const root = document.querySelector("article");
  const controller = new AbortController();
  const oldRun = api.translateElement(root, { signal: controller.signal });
  controller.abort();
  api.restoreTranslations(root);
  const newRun = await api.translateElement(root);
  assert.equal(newRun.translated, 1);
  finishOldRequest(["过期译文"]);
  await oldRun;
  assert.deepEqual(
    [...document.querySelectorAll(".tf-translation")].map((node) => node.textContent),
    ["当前译文"],
  );
});

test("rejects empty translation responses after the single-paragraph fallback", async () => {
  const { api, document, calls } = await translationFixture(
    "<article><p>First paragraph</p><p>Second paragraph</p></article>",
    async () => [],
  );
  const result = await api.translateElement(document.querySelector("article"));
  assert.equal(calls.length, 2);
  assert.equal(calls[0].length, 2);
  assert.equal(calls[1].length, 1);
  assert.equal(result.translated, 0);
  assert.equal(result.failed, 2);
  assert.match(result.error.message, /无法对齐/);
  assert.equal(document.querySelectorAll(".tf-translation").length, 0);
});

test("counts blank translation text as a failure with a useful error", async () => {
  const { api, document } = await translationFixture(
    "<article><p>Hello world</p></article>",
    async () => ["   "],
  );
  const result = await api.translateElement(document.querySelector("article"));
  assert.equal(result.translated, 0);
  assert.equal(result.failed, 1);
  assert.match(result.error.message, /空白结果/);
  assert.equal(document.querySelectorAll(".tf-translation").length, 0);
});

test("falls back to individual paragraphs if a batch loses its separators", async () => {
  let requests = 0;
  const { api, document, calls } = await translationFixture(
    "<article><p>First paragraph</p><p>Second paragraph</p></article>",
    async (texts) => {
      requests += 1;
      return requests === 1 ? ["合并的译文"] : texts.map((text) => `译文：${text}`);
    },
  );
  const result = await api.translateElement(document.querySelector("article"));
  assert.equal(calls.length, 3);
  assert.equal(result.translated, 2);
  assert.equal(result.failed, 0);
  assert.deepEqual(
    [...document.querySelectorAll(".tf-translation")].map((node) => node.textContent),
    ["译文：First paragraph", "译文：Second paragraph"],
  );
});


test("automatic bilingual detection distinguishes English prose from Chinese names and code",async()=>{
 const {api,document}=await translationFixture('<article id="english"><p>This English article explains how to build reliable agents.</p></article><article id="chinese"><p>这是一篇中文报道，介绍 OpenAI 和 Claude 的产品更新。</p></article><article id="code"><pre><code>function example returns a value from the model</code></pre></article>');
 assert.equal(api.hasEnglishParagraphs(document.querySelector('#english')),true);
 assert.equal(api.hasEnglishParagraphs(document.querySelector('#chinese')),false);
 assert.equal(api.hasEnglishParagraphs(document.querySelector('#code')),false);
});

test("Chinese daily digest headings with English product names are not translated", async () => {
  const { api, document, calls } = await translationFixture(`<article>
    <h1>AI 早报 2026-12-02</h1>
    <p>视频版：<a href="https://example.test/video">YouTube</a> ｜ 哔哩哔哩</p>
    <h2>Amazon 发布其首款自研开放权重模型 Ergo ↗ #1</h2>
    <p>Antigravity 重置 Gemini 配额，部分模型将退出 ↗ #2</p>
    <p>OpenAI 发布网络安全模型 GPT-6.2 Cyber，扩大与 AWS 合作 ↗ #4</p>
    <p>Google DeepMind 发布并开源 CellGemma，预测细胞反应 ↗ #7</p>
    <p>AgentScope 发布并开源决策模型 Piccolo：27B 登顶视觉榜 ↗ #8</p>
    <p>Artificial Analysis 推出独立 AI 安全指数 ↗ #16</p>
    <p>NVIDIA 与 Cerebras 宣布多年战略合作 ↗ #19</p>
    <p>博主爆料：谷歌 Nano Banana 3 已准备上线 Gemini 网页版 ↗ #21</p>
  </article>`);
  const root = document.querySelector('article');
  const original = root.innerHTML;
  assert.equal(api.hasEnglishParagraphs(root), false);
  const result = await api.translateElement(root);
  assert.equal(result.total, 0);
  assert.equal(result.translated, 0);
  assert.equal(calls.length, 0);
  assert.equal(root.innerHTML, original);
});

test("mixed articles translate English prose, including Chinese proper names, without duplicating Chinese headings", async () => {
  const { api, document, calls } = await translationFixture(`<article>
    <h2>Artificial Analysis 推出独立 AI 安全指数</h2>
    <p>This English paragraph describes a new language model.</p>
    <p>The model called 深度求索 can solve difficult reasoning problems in English.</p>
    <p>Google DeepMind 在 Antigravity 上线三项文献功能</p>
  </article>`);
  const root = document.querySelector('article');
  assert.equal(api.hasEnglishParagraphs(root), true);
  const result = await api.translateElement(root);
  assert.equal(result.total, 2);
  assert.equal(result.translated, 2);
  assert.equal(calls.flat().length, 2);
  assert.ok(calls.flat().every(text => /This English|The model called/.test(text)));
  assert.equal(root.querySelectorAll('.tf-translation').length, 2);
});

test("spacing-only echoes are not displayed or counted as translations", async () => {
  const { api, document, calls } = await translationFixture(
    '<article><p>Gemini 和 <b>Codex</b></p><p>Hello world</p></article>',
    async () => ['Gemini和<b>Codex</b>', 'Hello\u200b　world'],
  );
  const root = document.querySelector('article');
  const original = root.innerHTML;
  const result = await api.translateElement(root);
  assert.equal(calls.flat().length, 2);
  assert.equal(result.translated, 0);
  assert.equal(result.failed, 0);
  assert.equal(root.querySelectorAll('.tf-translation').length, 0);
  assert.equal(root.innerHTML, original);
});

test("running translation twice does not append another sibling translation", async () => {
  const { api, document, calls } = await translationFixture('<article><p>Hello world</p></article>');
  const root = document.querySelector('article');
  assert.equal((await api.translateElement(root)).translated, 1);
  assert.equal((await api.translateElement(root)).translated, 0);
  assert.equal(calls.flat().length, 1);
  assert.equal(root.querySelectorAll('.tf-translation').length, 1);
  api.restoreTranslations(root);
  assert.equal(root.querySelectorAll('.tf-translation').length, 0);
  assert.equal((await api.translateElement(root)).translated, 1);
});
