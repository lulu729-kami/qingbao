// Run with: node --test scripts/embedded-translation.test.mjs
// TRANSLATION_TEST_DEPS may point at an external jsdom installation prefix.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import test from "node:test";
import { TextEncoder } from "node:util";

const require = createRequire(
  process.env.TRANSLATION_TEST_DEPS
    ? resolve(process.env.TRANSLATION_TEST_DEPS, "package.json")
    : import.meta.url,
);
const { JSDOM } = require("jsdom");
const source = await readFile(new URL("../src-tauri/src/embedded_translation.js", import.meta.url), "utf8");

function fixture(request, html = "<main><article><h1>Hello world</h1><p>This is the original article paragraph.</p><p>这是一段中文，不需要翻译。</p></article></main><input>") {
  const dom = new JSDOM(`<!doctype html><html><body>${html}</body></html>`, {
    url: "https://example.com/article",
    runScripts: "outside-only",
  });
  const { window } = dom;
  const calls = [];
  const reports = [];
  window.TextEncoder = TextEncoder;
  window.HTMLElement.prototype.getClientRects = () => [{ top: 100, left: 0, width: 500, height: 50 }];
  window.HTMLElement.prototype.getBoundingClientRect = () => ({ top: 100, left: 0, width: 500, height: 50 });
  window.document.elementFromPoint = () => window.document.querySelector("article p");
  window.scrollBy = () => {};
  window.__TAURI_INTERNALS__ = {
    invoke: async (command, args) => {
      if (command === "report_embedded_translation") {
        reports.push(args);
        return;
      }
      assert.equal(command, "translate_html");
      calls.push(args.texts);
      return request ? request(args.texts) : args.texts.map((text) => `译文：${text}`);
    },
  };
  window.eval(source);
  const hotkey = (target = window.document.body) => {
    const event = new window.KeyboardEvent("keydown", {
      code: "KeyE", key: "e", altKey: true, bubbles: true, cancelable: true,
    });
    target.dispatchEvent(event);
    return event;
  };
  return { dom, window, document: window.document, calls, reports, hotkey };
}

test("Alt+E translates visible article paragraphs in green and a second Alt+E restores them", async () => {
  const { dom, window, document, calls, reports, hotkey } = fixture();
  try {
    const firstEvent = hotkey();
    await new Promise(setImmediate);
    assert.equal(firstEvent.defaultPrevented, true);
    assert.equal(calls.length, 1);
    assert.equal(calls[0].length, 2);
    const translations = [...document.querySelectorAll(".mudu-embedded-translation")];
    assert.equal(translations.length, 2);
    assert.equal(translations[0].previousElementSibling.tagName, "H1");
    assert.equal(translations[1].previousElementSibling.textContent, "This is the original article paragraph.");
    assert.equal(translations[1].style.color, "rgb(69, 185, 137)");
    assert.equal(translations[1].lang, "zh-CN");
    assert.equal(reports.at(-1).state, "on");
    hotkey();
    await new Promise(setImmediate);
    assert.equal(document.querySelectorAll(".mudu-embedded-translation").length, 0);
    assert.equal(reports.at(-1).state, "off");
    assert.equal(window.document.querySelector("h1").textContent, "Hello world");
  } finally { dom.window.close(); }
});

test("Alt+E inside an input does not start translation or consume the key", async () => {
  const { dom, document, calls, hotkey } = fixture();
  try {
    const event = hotkey(document.querySelector("input"));
    await new Promise(setImmediate);
    assert.equal(event.defaultPrevented, false);
    assert.equal(calls.length, 0);
  } finally { dom.window.close(); }
});

test("toggling off during a request prevents its late response from being inserted", async () => {
  let complete;
  const { dom, window, document, reports } = fixture(
    () => new Promise((resolve) => { complete = resolve; }),
  );
  try {
    const pending = window.__muduTranslation.toggle();
    assert.equal(reports.at(-1).state, "loading");
    await window.__muduTranslation.toggle();
    assert.equal(reports.at(-1).state, "off");
    complete(["过期标题", "过期正文"]);
    await pending;
    assert.equal(document.querySelectorAll(".mudu-embedded-translation").length, 0);
    assert.equal(reports.at(-1).state, "off");
  } finally { dom.window.close(); }
});

test("backend failures preserve the error message and leave translation off", async () => {
  const { dom, window, document, reports } = fixture(async () => {
    throw new Error("翻译服务返回 HTTP 503");
  });
  try {
    await window.__muduTranslation.toggle();
    assert.equal(reports.at(-1).state, "off");
    assert.equal(reports.at(-1).message, "翻译服务返回 HTTP 503");
    assert.equal(document.querySelectorAll(".mudu-embedded-translation").length, 0);
  } finally { dom.window.close(); }
});

test("SPA navigation cancels an old request before the page's response arrives", async () => {
  let complete;
  const { dom, window, document, reports } = fixture(
    () => new Promise((resolve) => { complete = resolve; }),
  );
  try {
    const pending = window.__muduTranslation.toggle();
    window.history.pushState({}, "", "/next-article");
    document.querySelector("h1").textContent = "Next article";
    assert.equal(reports.at(-1).state, "off");
    complete(["旧页面标题", "旧页面正文"]);
    await pending;
    assert.equal(document.querySelectorAll(".mudu-embedded-translation").length, 0);
    assert.equal(document.querySelector("h1").textContent, "Next article");
    assert.equal(reports.at(-1).state, "off");
  } finally { dom.window.close(); }
});

test("capabilities isolate library access to main and remote access to two translation commands", async () => {
  const base = new URL("../src-tauri/", import.meta.url);
  const main = JSON.parse(await readFile(new URL("capabilities/main.json", base), "utf8"));
  const remote = JSON.parse(await readFile(new URL("capabilities/embedded-translation.json", base), "utf8"));
  const permission = await readFile(new URL("permissions/embedded-translation.toml", base), "utf8");
  assert.deepEqual(main.webviews, ["main"]);
  assert.equal(main.windows, undefined);
  assert.equal(main.remote, undefined);
  assert.deepEqual(main.permissions, ["core:default", "library"]);
  assert.deepEqual(remote.webviews, ["site-embed"]);
  assert.equal(remote.windows, undefined);
  assert.equal(remote.local, false);
  assert.deepEqual(remote.permissions, ["embedded-translation"]);
  assert.deepEqual(remote.remote.urls, ["http://*", "https://*"]);
  const allowed = permission.match(/commands\.allow\s*=\s*\[([^\]]+)\]/)?.[1].match(/"([^"]+)"/g).map((value) => JSON.parse(value));
  assert.deepEqual(allowed, ["translate_html", "report_embedded_translation"]);
  const invoked = [...source.matchAll(/invoke\("([^"]+)"/g)].map((match) => match[1]);
  assert.deepEqual([...new Set(invoked)].sort(), [...allowed].sort());
});
